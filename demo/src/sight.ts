/**
 * Tells when an element comes into view or leaves it. A busy page gets several reports at once, the oldest first, and
 * only the last one is still true.
 */
export function onSight(
  element: Element,
  tell: (report: IntersectionObserverEntry, observer: IntersectionObserver) => void,
  options?: IntersectionObserverInit,
): void {
  new IntersectionObserver((reports, observer) => tell(reports.at(-1)!, observer), options).observe(element);
}
