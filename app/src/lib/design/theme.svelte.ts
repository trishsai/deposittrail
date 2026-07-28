export type Theme = 'system' | 'light' | 'dark';
const media = matchMedia('(prefers-color-scheme: dark)');
export const theme = $state<{ choice: Theme }>({
  choice: (localStorage.getItem('dt-theme') as Theme | null) ?? 'system',
});
export function applyTheme(choice: Theme = theme.choice) {
  theme.choice = choice;
  localStorage.setItem('dt-theme', choice);
  document.documentElement.dataset.theme = choice === 'system' ? (media.matches ? 'dark' : 'light') : choice;
}
media.addEventListener('change', () => theme.choice === 'system' && applyTheme());
