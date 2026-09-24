//! Local AI investigator. Tools are read-only; Rust computes money; changes need approval.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::api::types::{
    ActionDecideReq, ActionProposeReq, AgentReleased, AgentStatus, Alternative, BusinessIdReq,
    Citation, Confidence, Decision, DecisionState, Empty, Engine, Finding, Investigation,
    InvestigationIdReq, InvestigationStartReq, InvestigationStarted, InvestigationStatus,
    InvestigationStep, InvestigationSummary, Money, Proposal, ProposedAction, RecordRef, RefKind,
    StepKind, SuggestedQuestion, SuggestedQuestionsReq,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::dates::now_utc;
use crate::error::{ApiError, ApiResult};
use crate::jobs::JobHandle;

pub mod model;
pub mod ollama;
pub mod rules;
pub mod tools;
pub mod validate;

const MEMORY_NOTE: &str = "A local model uses extra memory while it runs, roughly the size of \
its file plus about 1 GB. It is loaded only for an investigation and unloaded about a minute \
later. Everything else in the app works without it.";

/// The wire name of a unit enum, such as `bank_transaction`.
fn code<T: Serialize>(value: T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn from_code<T: DeserializeOwned>(code: &str) -> Option<T> {
    serde_json::from_value(Value::String(code.to_string())).ok()
}

/// The AI settings that matter here.
pub(crate) struct AiSettings {
    pub(crate) enabled: bool,
    pub(crate) url: String,
    pub(crate) model: Option<String>,
}

pub(crate) fn ai_settings(ctx: &Ctx, business_id: Option<i64>) -> ApiResult<AiSettings> {
    let all = ctx.db.read(|c| crate::settings::all(c, business_id))?;
    let text =
        |k: &str| all.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    Ok(AiSettings {
        enabled: all.get("ai.enabled") != Some(&Value::Bool(false)),
        url: ollama::url(text("ai.ollama_url").as_deref()),
        model: text("ai.model"),
    })
}

/// Op `agent_status`. Whether a local model runtime is installed, running and which models exist.
pub fn status(ctx: &Ctx, _req: Empty) -> ApiResult<AgentStatus> {
    let settings = ai_settings(ctx, None)?;
    let running = ollama::is_running(&settings.url);
    let installed = running || ollama::binary().is_some();
    let models = match running {
        true => ollama::models(&settings.url).unwrap_or_default(),
        false if installed => ollama::models_on_disk(),
        false => Vec::new(),
    };
    let selected_model = ollama::choose(&models, settings.model.as_deref());
    let engine = if settings.enabled && installed && selected_model.is_some() {
        Engine::Model
    } else {
        Engine::Rules
    };
    Ok(AgentStatus {
        installed,
        running,
        models,
        selected_model,
        engine,
        memory_note: MEMORY_NOTE.into(),
    })
}

/// The table behind a record kind that can be asked about.
fn table_of(kind: RefKind) -> Option<&'static str> {
    Some(match kind {
        RefKind::BankTransaction => "bank_transactions",
        RefKind::Sale => "sales",
        RefKind::Payout => "payouts",
        RefKind::Invoice => "customer_invoices",
        RefKind::Customer => "customers",
        RefKind::VendorBill => "vendor_bills",
        RefKind::Vendor => "vendors",
        RefKind::Processor => "processors",
        RefKind::ProcessorFee => "processor_fees",
        RefKind::Chargeback => "chargebacks",
        RefKind::RecurringSeries => "recurring_series",
        RefKind::Exception => "exception_cases",
        RefKind::MatchGroup => "match_groups",
        _ => return None,
    })
}

/// Op `investigation_start`. Start an investigation job (model or rules).
pub fn investigation_start(
    ctx: &Ctx,
    req: InvestigationStartReq,
) -> ApiResult<InvestigationStarted> {
    let question = tools::clean(&req.question, 500);
    if question.is_empty() {
        return Err(ApiError::invalid("type a question first"));
    }
    let business_id = req.business_id;
    let id = ctx.db.write(|tx| {
        crate::business::get(tx, business_id)?;
        if let Some(r) = req.context {
            let found = table_of(r.kind).map(|t| {
                tx.query_row(&format!("SELECT 1 FROM {t} WHERE business_id = ?1 AND id = ?2"), [business_id, r.id], |_| Ok(()))
                    .optional()
            });
            if !matches!(found, Some(Ok(Some(())))) {
                return Err(ApiError::not_found("the record you are asking about"));
            }
        }
        tx.execute(
            "INSERT INTO investigations (business_id, question, context_kind, context_id, engine, status, started_at)
             VALUES (?1, ?2, ?3, ?4, 'rules', 'running', ?5)",
            params![business_id, question, req.context.map(|r| code(r.kind)), req.context.map(|r| r.id), now_utc()],
        )?;
        Ok(tx.last_insert_rowid())
    })?;

    let request = InvestigationStartReq { question, ..req };
    let job_id = ctx.jobs.spawn(ctx, Some(business_id), "investigation", move |ctx, job| {
        let outcome = run(ctx, id, &request, job);
        if let Err(e) = &outcome {
            let status = if job.is_canceled() { "canceled" } else { "failed" };
            ctx.db.write(|tx| {
                tx.execute(
                    "UPDATE investigations SET status = ?2, answer = ?3, finished_at = ?4 WHERE id = ?1",
                    params![id, status, (status == "failed").then(|| e.to_string()), now_utc()],
                )?;
                Ok(())
            })?;
        }
        outcome.map(|()| json!({ "investigation_id": id }))
    })?;
    ctx.db.write(|tx| {
        tx.execute("UPDATE investigations SET job_id = ?2 WHERE id = ?1", [id, job_id])?;
        Ok(())
    })?;
    Ok(InvestigationStarted { investigation_id: id, job_id })
}

/// The job: rules first, then the model's explanation if one is available.
fn run(ctx: &Ctx, id: i64, request: &InvestigationStartReq, job: &JobHandle) -> ApiResult<()> {
    let cancel = || job.is_canceled();
    job.progress(0, Some(3), "Gathering records")?;
    let mut draft = rules::investigate(ctx, request, &cancel)?;
    let settings = ai_settings(ctx, Some(request.business_id))?;
    let mut used_model = None;

    if request.use_model.unwrap_or(true) && settings.enabled {
        job.progress(1, Some(3), "Asking the local model")?;
        match ask_model(ctx, request, &settings, &mut draft, &cancel) {
            Ok(model) => used_model = model,
            Err(e) if job.is_canceled() => return Err(e),
            // Every failure of the model leaves the rule-based result standing.
            Err(e) => draft.steps.push(rules::DraftStep {
                kind: StepKind::Check,
                title: "The local model was not used".into(),
                detail: Some(format!(
                    "{e}. The explanation shown was written by the built-in rules."
                )),
                tool: None,
                args: None,
                result_summary: None,
            }),
        }
    }
    job.progress(2, Some(3), "Saving")?;
    if job.is_canceled() {
        return Err(ApiError::Conflict("the investigation was stopped".into()));
    }
    save(ctx, request.business_id, id, &draft, used_model.as_deref())
}

/// One model run at a time: two would double the memory use.
pub(crate) static MODEL_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A server that answers and a model on it, starting the server only if there is something
/// for it to run. The caller holds an [`ollama::InUse`], so both are released afterwards.
pub(crate) fn ready_model(
    url: &str,
    wanted: Option<&str>,
    cancel: &dyn Fn() -> bool,
) -> ApiResult<String> {
    let no_model = || ApiError::Unavailable("no local model is installed".into());
    if !ollama::is_running(url)
        && ollama::binary().is_some()
        && ollama::choose(&ollama::models_on_disk(), wanted).is_none()
    {
        return Err(no_model());
    }
    ollama::ensure_running(url, cancel)?;
    ollama::choose(&ollama::models(url)?, wanted).ok_or_else(no_model)
}

fn ask_model(
    ctx: &Ctx,
    request: &InvestigationStartReq,
    settings: &AiSettings,
    draft: &mut rules::Draft,
    cancel: &dyn Fn() -> bool,
) -> ApiResult<Option<String>> {
    // With nothing found there is nothing to explain, and a question the rules did not
    // understand must not be answered with something else, so no model is loaded.
    if draft.findings.is_empty() || draft.intent == rules::Intent::NotUnderstood {
        return Ok(None);
    }
    let _turn = MODEL_TURN.lock().unwrap_or_else(|e| e.into_inner());
    let _in_use = ollama::InUse::begin();
    let model = ready_model(&settings.url, settings.model.as_deref(), cancel)?;
    let used = model::explain(
        ctx,
        request.business_id,
        &settings.url,
        &model,
        &request.question,
        draft,
        cancel,
    )?;
    Ok(used.then_some(model))
}

/// Write the whole result in one transaction.
fn save(
    ctx: &Ctx,
    business_id: i64,
    id: i64,
    draft: &rules::Draft,
    model_name: Option<&str>,
) -> ApiResult<()> {
    ctx.db.write(|tx| {
        let now = now_utc();
        for (seq, s) in (1_i64..).zip(&draft.steps) {
            tx.execute(
                "INSERT INTO investigation_steps (business_id, investigation_id, seq, kind, title, detail, tool,
                     tool_args_json, result_summary, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![business_id, id, seq, code(s.kind), s.title, s.detail, s.tool,
                    s.args.as_ref().map(Value::to_string), s.result_summary, now],
            )?;
        }
        for (seq, f) in (1_i64..).zip(&draft.findings) {
            tx.execute(
                "INSERT INTO investigation_findings (business_id, investigation_id, seq, statement, confidence,
                     amount_minor, currency) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![business_id, id, seq, f.statement, code(f.confidence), f.amount,
                    f.amount.map(|_| draft.currency.as_str())],
            )?;
            let finding_id = tx.last_insert_rowid();
            for c in &f.cites {
                tx.execute(
                    "INSERT INTO investigation_citations (business_id, investigation_id, finding_id, record_kind,
                         record_id, source_row_id, label) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![business_id, id, finding_id, code(c.kind), c.id, c.source_row_id, tools::clean(&c.label, 120)],
                )?;
            }
        }
        let changed = tx.execute(
            "UPDATE investigations SET status = 'completed', engine = ?2, model_name = ?3, answer = ?4,
                 uncertainty_json = ?5, alternatives_json = ?6, missing_data_json = ?7,
                 proposed_action_json = ?8, finished_at = ?9 WHERE id = ?1",
            params![
                id,
                if model_name.is_some() { "model" } else { "rules" },
                model_name,
                draft.answer(),
                serde_json::to_string(&draft.uncertainty)?,
                serde_json::to_string(&draft.alternatives)?,
                serde_json::to_string(&draft.missing)?,
                draft.proposed.as_ref().map(serde_json::to_string).transpose()?,
                now,
            ],
        )?;
        if changed != 1 {
            return Err(ApiError::not_found("that investigation"));
        }
        Ok(())
    })
}

fn context_of(kind: Option<String>, id: Option<i64>) -> Option<RecordRef> {
    Some(RecordRef { kind: from_code(&kind?)?, id: id? })
}

/// A running investigation whose job is gone can never finish.
fn status_of(
    conn: &Connection,
    status: &str,
    job_id: Option<i64>,
) -> ApiResult<InvestigationStatus> {
    let parsed = from_code(status).unwrap_or(InvestigationStatus::Failed);
    if parsed != InvestigationStatus::Running {
        return Ok(parsed);
    }
    let job = match job_id {
        Some(id) => conn
            .query_row("SELECT status FROM jobs WHERE id = ?1", [id], |r| r.get::<_, String>(0))
            .optional()?,
        None => Some("running".into()),
    };
    Ok(match job.as_deref() {
        Some("queued" | "running") => InvestigationStatus::Running,
        Some("canceled") => InvestigationStatus::Canceled,
        _ => InvestigationStatus::Failed,
    })
}

fn citations(conn: &Connection, id: i64) -> ApiResult<Vec<(i64, Citation)>> {
    let mut stmt = conn.prepare(
        "SELECT finding_id, record_kind, record_id, source_row_id, label
         FROM investigation_citations WHERE investigation_id = ?1 ORDER BY id",
    )?;
    let rows = stmt
        .query_map([id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let ids: Vec<i64> = rows.iter().filter_map(|r| r.3).collect();
    let sources = crate::shared::source_refs(conn, &ids)?;
    Ok(rows
        .into_iter()
        .filter_map(|(finding, kind, record, source, label)| {
            let r#ref = RecordRef { kind: from_code(&kind)?, id: record };
            let sources = source.and_then(|s| sources.get(&s).cloned()).into_iter().collect();
            Some((finding, Citation { r#ref, label, sources }))
        })
        .collect())
}

/// Op `investigation_get`. Steps, findings, citations, uncertainty and proposed action.
pub fn investigation_get(ctx: &Ctx, req: InvestigationIdReq) -> ApiResult<Investigation> {
    let (business_id, id) = (req.business_id, req.investigation_id);
    ctx.db.read(|c| {
        let currency = crate::business::get(c, business_id)?.currency;
        let mut investigation = c
            .query_row(
                "SELECT question, context_kind, context_id, engine, model_name, status, answer, uncertainty_json,
                        alternatives_json, missing_data_json, proposed_action_json, job_id, started_at, finished_at
                 FROM investigations WHERE business_id = ?1 AND id = ?2",
                [business_id, id],
                |r| {
                    let list = |s: String| serde_json::from_str::<Vec<String>>(&s).unwrap_or_default();
                    Ok((
                        Investigation {
                            id,
                            question: r.get(0)?,
                            context: context_of(r.get(1)?, r.get(2)?),
                            engine: from_code(&r.get::<_, String>(3)?).unwrap_or(Engine::Rules),
                            model_name: r.get(4)?,
                            status: InvestigationStatus::Running,
                            job_id: r.get(11)?,
                            steps: Vec::new(),
                            answer: r.get(6)?,
                            findings: Vec::new(),
                            uncertainty: list(r.get(7)?),
                            alternatives: serde_json::from_str::<Vec<Alternative>>(&r.get::<_, String>(8)?).unwrap_or_default(),
                            missing_data: list(r.get(9)?),
                            proposed_action: r.get::<_, Option<String>>(10)?.and_then(|s| serde_json::from_str::<ProposedAction>(&s).ok()),
                            started_at: r.get(12)?,
                            finished_at: r.get(13)?,
                        },
                        r.get::<_, String>(5)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("that investigation"))
            .and_then(|(mut i, status)| {
                i.status = status_of(c, &status, i.job_id)?;
                Ok(i)
            })?;
        investigation.steps = c
            .prepare("SELECT seq, kind, title, detail, tool, result_summary, at FROM investigation_steps WHERE investigation_id = ?1 ORDER BY seq")?
            .query_map([id], |r| {
                Ok(InvestigationStep {
                    seq: r.get(0)?,
                    kind: from_code(&r.get::<_, String>(1)?).unwrap_or(StepKind::Check),
                    title: r.get(2)?,
                    detail: r.get(3)?,
                    tool: r.get(4)?,
                    result_summary: r.get(5)?,
                    at: r.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let cites = citations(c, id)?;
        let mut stmt = c.prepare(
            "SELECT id, seq, statement, confidence, amount_minor, currency FROM investigation_findings
             WHERE investigation_id = ?1 ORDER BY seq",
        )?;
        investigation.findings = stmt
            .query_map([id], |r| {
                let finding_id: i64 = r.get(0)?;
                let unit: Option<String> = r.get(5)?;
                Ok(Finding {
                    seq: r.get(1)?,
                    statement: r.get(2)?,
                    confidence: from_code(&r.get::<_, String>(3)?).unwrap_or(Confidence::Low),
                    amount: r.get::<_, Option<i64>>(4)?.map(|m| Money::new(m, unit.unwrap_or_else(|| currency.clone()))),
                    citations: cites.iter().filter(|c| c.0 == finding_id).map(|c| c.1.clone()).collect(),
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(investigation)
    })
}

/// Op `investigation_list`. Past investigations.
pub fn investigation_list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<InvestigationSummary>> {
    ctx.db.read(|c| {
        let rows = c
            .prepare(
                "SELECT id, question, context_kind, context_id, status, job_id, started_at FROM investigations
                 WHERE business_id = ?1 ORDER BY id DESC LIMIT 100",
            )?
            .query_map([req.business_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, context_of(r.get(2)?, r.get(3)?),
                    r.get::<_, String>(4)?, r.get::<_, Option<i64>>(5)?, r.get::<_, String>(6)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(id, question, context, status, job, started_at)| {
                Ok(InvestigationSummary { id, question, context, status: status_of(c, &status, job)?, started_at })
            })
            .collect()
    })
}

const BILLS_QUESTION: &str = "What bills could hurt next week's cash balance?";
const TRANSFER_QUESTION: &str = "Which invoices might the latest transfer pay?";

/// Op `suggested_questions`. Questions that fit a record or the business.
pub fn suggested_questions(
    ctx: &Ctx,
    req: SuggestedQuestionsReq,
) -> ApiResult<Vec<SuggestedQuestion>> {
    let ask = |q: &str| SuggestedQuestion { question: q.into(), context: req.context };
    if let Some(r) = req.context {
        let questions: &[&str] = match r.kind {
            RefKind::BankTransaction => &[
                "Which invoices might this transfer pay?",
                "Why is this deposit less than the sales?",
                "Where did this money come from?",
            ],
            RefKind::Sale => &["Where is the money from this sale?"],
            RefKind::Payout => {
                &["Has this payout arrived?", "Why is this payout less than the sales?"]
            }
            RefKind::Invoice | RefKind::Customer => {
                &["Has a transfer arrived that might pay this invoice?"]
            }
            RefKind::Processor | RefKind::ProcessorFee => &["Which fees changed this quarter?"],
            RefKind::VendorBill => {
                &["Has this bill been paid?", "Are this supplier's prices rising?"]
            }
            RefKind::Vendor => &["Are this supplier's prices rising?"],
            RefKind::Chargeback => &["What documents are missing for this chargeback?"],
            RefKind::RecurringSeries => &["Has this charge gone up?"],
            RefKind::Exception => &["What happened here and what should I do?"],
            _ => &[],
        };
        return Ok(questions.iter().map(|q| ask(q)).collect());
    }
    ctx.db.read(|c| {
        crate::business::get(c, req.business_id)?;
        let has = |sql: &str| -> ApiResult<bool> {
            Ok(c.query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM {sql} AND business_id = ?1)"),
                [req.business_id],
                |r| r.get(0),
            )?)
        };
        let mut out = Vec::new();
        for (from, question) in [
            ("sales WHERE 1", "Why did I receive less than I sold yesterday?"),
            ("payouts WHERE 1", "Is any payout missing?"),
            ("processor_fees WHERE 1", "Which fees changed this quarter?"),
            ("vendor_bills WHERE status <> 'paid'", BILLS_QUESTION),
            ("vendor_bill_lines WHERE 1", "Are any supplier prices rising?"),
            (
                "chargebacks WHERE status = 'needs_response'",
                "What documents are missing for this chargeback?",
            ),
            (
                "bank_transactions WHERE amount_minor < 0",
                "Which subscriptions became more expensive?",
            ),
            ("customer_invoices WHERE status IN ('open','partial')", TRANSFER_QUESTION),
        ] {
            if has(from)? {
                out.push(ask(question));
            }
        }
        // Two of the examples name someone from the business, when there is someone to name.
        let name = |sql: &str| -> ApiResult<Option<String>> {
            Ok(c.query_row(sql, [req.business_id], |r| r.get::<_, String>(0))
                .optional()?
                .map(|n| tools::clean(&n, 60)))
        };
        let vendor = name(
            "SELECT v.name FROM vendor_bills b JOIN vendors v ON v.id = b.vendor_id
             WHERE b.business_id = ?1 AND b.status IN ('received','approved','scheduled','partial')
             ORDER BY b.due_on, b.id LIMIT 1",
        )?;
        let customer = name(
            "SELECT c.name FROM customer_invoices i JOIN customers c ON c.id = i.customer_id
             WHERE i.business_id = ?1 AND i.status IN ('open','partial')
             GROUP BY c.id ORDER BY sum(i.amount_minor) DESC, c.id LIMIT 1",
        )?;
        for (replaces, question) in [
            (BILLS_QUESTION, vendor.map(|v| format!("Can we pay {v} on Friday?"))),
            (TRANSFER_QUESTION, customer.map(|c| format!("What if {c} pays two weeks late?"))),
        ] {
            let at = out.iter().position(|q| q.question == replaces);
            if let (Some(at), Some(question)) = (at, question) {
                out[at] = ask(&question);
            }
        }
        Ok(out)
    })
}

fn decision(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Decision> {
    conn.query_row(
        "SELECT action, subject_kind, subject_id, state, proposed_by, note, created_at, decided_at, undone_at,
                before_json, after_json FROM approval_decisions WHERE business_id = ?1 AND id = ?2",
        [business_id, id],
        |r| {
            let json = |s: Option<String>| s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
            Ok(Decision {
                id,
                action: r.get(0)?,
                subject: RecordRef {
                    kind: from_code(&r.get::<_, String>(1)?).unwrap_or(RefKind::Decision),
                    id: r.get(2)?,
                },
                state: from_code(&r.get::<_, String>(3)?).unwrap_or(DecisionState::Pending),
                proposed_by: r.get(4)?,
                note: r.get(5)?,
                created_at: r.get(6)?,
                decided_at: r.get(7)?,
                undone_at: r.get(8)?,
                before: json(r.get(9)?),
                after: json(r.get(10)?),
            })
        },
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("that proposed change"))
}

/// Op `action_propose`. Record a pending change; changes nothing.
pub fn action_propose(ctx: &Ctx, req: ActionProposeReq) -> ApiResult<Proposal> {
    let business_id = req.business_id;
    ctx.db.write(|tx| {
        let checked = validate::check_action(tx, business_id, &req.op, &req.args)?;
        // A change attributed to an investigation must be exactly the one it proposed.
        if let Some(investigation) = req.investigation_id {
            let stored: Option<String> = tx
                .query_row(
                    "SELECT proposed_action_json FROM investigations WHERE business_id = ?1 AND id = ?2",
                    [business_id, investigation],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| ApiError::not_found("that investigation"))?;
            let matches = stored
                .and_then(|s| serde_json::from_str::<ProposedAction>(&s).ok())
                .is_some_and(|p| p.op == req.op && p.args == req.args);
            if !matches {
                return Err(ApiError::Conflict("that is not the change this investigation proposed".into()));
            }
        }
        let by = if req.investigation_id.is_some() { "agent" } else { "owner" };
        tx.execute(
            "INSERT INTO approval_decisions (business_id, action, subject_kind, subject_id, state, proposed_by,
                 investigation_id, args_json, created_at) VALUES (?1, ?2, ?3, ?4, 'pending', ?5, ?6, ?7, ?8)",
            params![business_id, req.op, checked.subject_kind, checked.subject_id, by, req.investigation_id,
                req.args.to_string(), now_utc()],
        )?;
        let id = tx.last_insert_rowid();
        audit::append(tx, NewAudit {
            business_id: Some(business_id),
            actor: if by == "agent" { "agent" } else { "owner" },
            action: "action.propose",
            entity: Some(("decision", id)),
            detail: json!({ "op": req.op }),
        })?;
        Ok(Proposal { decision: decision(tx, business_id, id)?, summary: checked.summary })
    })
}

/// Op `action_decide`. Owner approves (runs the op) or rejects. Logged.
pub fn action_decide(ctx: &Ctx, req: ActionDecideReq) -> ApiResult<Proposal> {
    let (business_id, id) = (req.business_id, req.decision_id);
    let state = if req.approve { "approved" } else { "rejected" };
    // Claim the pending row first so one proposal can never run twice.
    let (op, args, summary) = ctx.db.write(|tx| {
        let row: Option<(String, String, String)> = tx
            .query_row(
                "SELECT action, args_json, state FROM approval_decisions WHERE business_id = ?1 AND id = ?2",
                [business_id, id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((op, args, current)) = row else {
            return Err(ApiError::not_found("that proposed change"));
        };
        if current != "pending" {
            return Err(ApiError::Conflict("that change was already decided".into()));
        }
        let args: Value = serde_json::from_str(&args)?;
        // Records may have changed since the proposal; rejecting stays possible regardless.
        let summary = match validate::check_action(tx, business_id, &op, &args) {
            Ok(c) => c.summary,
            Err(e) if req.approve => return Err(e),
            Err(_) => "Rejected change".to_string(),
        };
        tx.execute(
            "UPDATE approval_decisions SET state = ?2, note = ?3, decided_at = ?4 WHERE id = ?1",
            params![id, state, req.note, now_utc()],
        )?;
        Ok((op, args, summary))
    })?;

    if req.approve {
        match crate::api::dispatch(ctx, &op, args) {
            Ok(result) => ctx.db.write(|tx| {
                tx.execute(
                    "UPDATE approval_decisions SET after_json = ?2 WHERE id = ?1",
                    params![id, result.to_string()],
                )?;
                Ok(())
            })?,
            Err(e) => {
                ctx.db.write(|tx| {
                    tx.execute("UPDATE approval_decisions SET state = 'pending', decided_at = NULL WHERE id = ?1", [id])?;
                    Ok(())
                })?;
                return Err(e);
            }
        }
    }
    ctx.db.write(|tx| {
        audit::append(
            tx,
            NewAudit {
                business_id: Some(business_id),
                actor: "owner",
                action: if req.approve { "action.approve" } else { "action.reject" },
                entity: Some(("decision", id)),
                detail: json!({ "op": op }),
            },
        )?;
        Ok(Proposal { decision: decision(tx, business_id, id)?, summary })
    })
}

/// Op `agent_release`. Unload the model and stop the runtime if the app started it.
pub fn release(_ctx: &Ctx, _req: Empty) -> ApiResult<AgentReleased> {
    Ok(AgentReleased { released: ollama::release() })
}
