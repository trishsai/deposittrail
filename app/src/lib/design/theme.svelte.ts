export type Theme = 'system' | 'light' | 'dark';
const media = matchMedia('(prefers-color-scheme: dark)');
const saved = localStorage.getItem('dt-theme') as Theme | null;
export const theme = $state<{ choice: Theme; dark: boolean }>({ choice: saved ?? 'system', dark: false });

export const isDark = (choice: Theme) => (choice === 'system' ? media.matches : choice === 'dark');

/** Sets the colours at once. `changeTheme` in front.ts is the way in for a person's own choice. */
export function applyTheme(choice: Theme = theme.choice) {
  theme.choice = choice;
  theme.dark = isDark(choice);
  localStorage.setItem('dt-theme', choice);
  document.documentElement.dataset.theme = theme.dark ? 'dark' : 'light';
}
media.addEventListener('change', () => theme.choice === 'system' && applyTheme());
