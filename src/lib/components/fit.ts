/** Attached to a textarea, keeps it as tall as its wrapped text (up to its max-height, then
 * it scrolls): again as it is typed in, when `value`, read here, changes, and when its width
 * does, as when its tab is first shown. Not `field-sizing: content`, which not every webview
 * has. */
export function fitField(value?: () => string) {
	return (el: HTMLTextAreaElement) => {
		const fit = () => {
			if (el.clientWidth === 0) return;
			el.style.height = 'auto';
			el.style.height = `${el.scrollHeight + el.offsetHeight - el.clientHeight}px`;
		};
		value?.();
		fit();
		let width = el.clientWidth;
		const observer = new ResizeObserver(() => {
			if (el.clientWidth === width) return;
			width = el.clientWidth;
			fit();
		});
		observer.observe(el);
		el.addEventListener('input', fit);
		return () => {
			observer.disconnect();
			el.removeEventListener('input', fit);
		};
	};
}
