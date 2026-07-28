/** Whether the sample tour is showing, where it is docked and which stops were opened.
 *  Kept in this browser profile; it is a reading aid, not a record. */
const read = <T>(key: string, or: T): T => {
  try {
    return (JSON.parse(localStorage.getItem(key) ?? 'null') as T | null) ?? or;
  } catch {
    return or;
  }
};
export const tour = $state({
  hidden: read('dt-tour-hidden', false),
  side: read<'left' | 'right'>('dt-tour-side', 'right'),
  seen: read<string[]>('dt-tour-seen', []),
});
export function saveTour() {
  localStorage.setItem('dt-tour-hidden', JSON.stringify(tour.hidden));
  localStorage.setItem('dt-tour-side', JSON.stringify(tour.side));
  localStorage.setItem('dt-tour-seen', JSON.stringify(tour.seen));
}
export function showTour(show = true) {
  tour.hidden = !show;
  saveTour();
}
