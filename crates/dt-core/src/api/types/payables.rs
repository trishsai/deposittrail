//! Vendor bills and supplier audit.

use super::{
    CategoryTag, Decision, Drill, EvidenceRow, IsoDate, Money, PageReq, PdfField, RecordRef,
    SourceRef,
};

dto! {
    #[derive(Copy, PartialEq, Eq)]
    pub enum BillStatus { Received, Approved, Scheduled, Partial, Paid, Void, Disputed }

    #[derive(Copy, PartialEq, Eq)]
    pub enum BillFlag {
        PossibleDuplicate, PaidTwice, PriceIncrease, NewSurcharge, QuantityMismatch,
        CreditOutstanding, Overdue, NeedsConfirmation,
    }

    #[ts(optional_fields = nullable)]
    pub struct BillsListReq {
        pub business_id: i64,
        pub status: Option<BillStatus>,
        pub vendor_id: Option<i64>,
        pub search: Option<String>,
        pub page: Option<PageReq>,
    }

    pub struct BillDuplicateReq {
        pub business_id: i64,
        pub bill_id: i64,
        pub duplicate_of: i64,
        pub note: Option<String>,
    }

    pub struct BillSummary {
        pub r#ref: RecordRef,
        pub vendor: RecordRef,
        pub vendor_name: String,
        pub number: Option<String>,
        pub issued_on: Option<IsoDate>,
        pub due_on: Option<IsoDate>,
        pub amount: Money,
        pub paid: Money,
        pub status: BillStatus,
        pub category: Option<CategoryTag>,
        pub flags: Vec<BillFlag>,
        pub source_file_id: i64,
        /// Set when the owner marked this bill as a copy. A copy counts in no total.
        pub duplicate_of: Option<RecordRef>,
    }

    pub struct BillList {
        pub rows: Vec<BillSummary>,
        pub total_count: i64,
        pub open_total: Money,
        pub open_drill: Drill,
        pub next_cursor: Option<String>,
    }

    /// Quantities and pack sizes are millionths; unit prices are millionths of a major unit.
    pub struct BillLine {
        pub line_no: i64,
        pub kind: String,
        pub description: String,
        pub product: Option<RecordRef>,
        pub quantity_micro: Option<i64>,
        pub unit: Option<String>,
        pub pack_size_micro: Option<i64>,
        pub pack_unit: Option<String>,
        pub unit_price_micro: Option<i64>,
        /// Price per base unit after pack size.
        pub effective_unit_price_micro: Option<i64>,
        pub total: Money,
        pub sources: Vec<SourceRef>,
    }

    pub struct BillDetail {
        pub summary: BillSummary,
        pub lines: Vec<BillLine>,
        pub payments: Vec<EvidenceRow>,
        pub purchase_order: Option<RecordRef>,
        pub sources: Vec<SourceRef>,
        pub pdf_fields: Vec<PdfField>,
        pub decisions: Vec<Decision>,
        /// The same vendor's bill before this one.
        pub prior: Option<PriorBill>,
    }

    pub struct PriorBill {
        pub r#ref: RecordRef,
        pub number: Option<String>,
        pub issued_on: IsoDate,
        pub amount: Money,
        /// This bill minus the prior one.
        pub difference: Money,
        /// What changed, line by line.
        pub changes: Vec<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct BillDecideReq { pub business_id: i64, pub bill_id: i64, pub note: Option<String> }

    pub struct BillDecision { pub decision: Decision, pub bill: BillSummary }

    #[derive(Copy, PartialEq, Eq)]
    pub enum DuplicateKind { Bill, CardCharge, DoublePayment }

    pub struct DuplicateGroup {
        pub kind: DuplicateKind,
        pub confidence_ppm: i64,
        pub reasons: Vec<String>,
        pub members: Vec<EvidenceRow>,
        /// Amount at risk of being paid twice.
        pub exposure: Money,
    }

    pub struct CreditRow {
        pub r#ref: RecordRef,
        pub vendor_name: String,
        pub number: Option<String>,
        pub issued_on: IsoDate,
        pub amount: Money,
        pub applied: Money,
        pub outstanding: Money,
        pub reason: Option<String>,
        pub drill: Drill,
    }

    pub struct ThreeWayReq { pub business_id: i64, pub bill_id: i64 }

    pub struct LineDifference { pub kind: String, pub text: String, pub amount: Option<Money> }

    pub struct ThreeWayLine {
        pub description: String,
        pub ordered_qty_micro: Option<i64>,
        pub received_qty_micro: Option<i64>,
        pub billed_qty_micro: Option<i64>,
        pub po_unit_price_micro: Option<i64>,
        pub bill_unit_price_micro: Option<i64>,
        pub differences: Vec<LineDifference>,
        pub sources: Vec<SourceRef>,
    }

    pub struct ThreeWay {
        pub bill: BillSummary,
        pub purchase_order: Option<RecordRef>,
        pub receiving: Vec<RecordRef>,
        pub lines: Vec<ThreeWayLine>,
        pub total_difference: Money,
    }

    /// What one bill charged for something.
    pub struct PricePoint {
        pub bill: RecordRef,
        pub date: IsoDate,
        /// Price of one ordered unit (a bag, a case).
        pub price: Money,
        /// What was ordered: "bag", "case"; `null` when the bill does not say.
        pub order_unit: Option<String>,
        /// Base units in one ordered unit, in millionths.
        pub pack_micro: Option<i64>,
        pub base_unit: String,
        /// Price per base unit, in millionths of a major unit.
        pub unit_price_micro: i64,
    }

    pub struct PriceChange {
        /// What the bills behind the change add up to; what `drill` opens onto.
        pub bills_total: Money,
        pub vendor: RecordRef,
        pub vendor_name: String,
        pub product: Option<RecordRef>,
        pub description: String,
        pub base_unit: String,
        pub previous_unit_micro: i64,
        pub current_unit_micro: i64,
        pub change_ppm: i64,
        pub previous_pack_micro: Option<i64>,
        pub current_pack_micro: Option<i64>,
        /// Total or case price looked the same while the pack shrank.
        pub hidden_by_pack_change: bool,
        /// The last bill at the old price, and the first at the new one.
        pub before: PricePoint,
        pub after: PricePoint,
        /// The last bill at the old price; `latest_bill` is always later.
        pub first_bill: RecordRef,
        pub latest_bill: RecordRef,
        pub monthly_impact: Option<Money>,
        /// The two prices and the change in a sentence an owner can read.
        pub calculation: String,
        pub drill: Drill,
    }

    pub struct Surcharge {
        /// Every time it was charged, added up; what `drill` opens onto.
        pub charged_total: Money,
        pub vendor: RecordRef,
        pub vendor_name: String,
        pub name: String,
        pub amount: Money,
        pub first_seen: IsoDate,
        pub is_new: bool,
        pub change_ppm: Option<i64>,
        pub drill: Drill,
    }

    #[ts(optional_fields = nullable)]
    pub struct ProductImpactReq { pub business_id: i64, pub product_id: Option<i64> }

    pub struct ProductImpact {
        pub product: RecordRef,
        pub name: String,
        pub base_unit: String,
        pub previous_unit_cost_micro: i64,
        pub current_unit_cost_micro: i64,
        pub change_ppm: i64,
        pub monthly_quantity_micro: Option<i64>,
        pub monthly_impact: Option<Money>,
        pub drill: Drill,
        /// The sold items the recipe file says this goes into; empty without one.
        pub used_in: Vec<UsedIn>,
    }

    /// How much of a product one sold item takes, and what that costs.
    pub struct UsedIn {
        pub item: RecordRef,
        pub name: String,
        /// Millionths of `unit` in one item.
        pub quantity_micro: i64,
        pub unit: String,
        /// In millionths of a major unit, at the old and the new price. Absent when the bill
        /// prices it in a unit that cannot be turned into `unit`.
        pub previous_cost_micro: Option<i64>,
        pub current_cost_micro: Option<i64>,
        pub difference_micro: Option<i64>,
    }

    pub struct ReorderRow {
        pub product: RecordRef,
        pub name: String,
        pub unit: String,
        pub on_hand_micro: i64,
        pub counted_on: IsoDate,
        pub weekly_usage_micro: Option<i64>,
        pub weeks_of_cover_ppm: Option<i64>,
        pub suggested_quantity_micro: Option<i64>,
        pub estimated_cost: Option<Money>,
        pub basis: String,
    }
}
