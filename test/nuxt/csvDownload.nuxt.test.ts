import { afterEach, expect, test, vi } from 'vitest';
import { downloadCsv } from '../../app/utils/csv';

const originalCreateObjectURL = URL.createObjectURL;
const originalRevokeObjectURL = URL.revokeObjectURL;
const originalCreateElement = document.createElement.bind(document);

afterEach(() => {
	URL.createObjectURL = originalCreateObjectURL;
	URL.revokeObjectURL = originalRevokeObjectURL;
	document.createElement = originalCreateElement;
	vi.useRealTimers();
});

test('downloadCsv prefixes the UTF-8 BOM and uses the requested filename', async () => {
	let capturedBlob: Blob | undefined;
	const createObjectURL = vi.fn((blob: Blob | MediaSource) => {
		capturedBlob = blob as Blob;
		return 'blob:test';
	});
	const revokeObjectURL = vi.fn();
	URL.createObjectURL = createObjectURL as typeof URL.createObjectURL;
	URL.revokeObjectURL = revokeObjectURL as typeof URL.revokeObjectURL;

	const anchor = document.createElement('a');
	const click = vi.spyOn(anchor, 'click').mockImplementation(() => undefined);
	document.createElement = ((tagName: string) =>
		tagName.toLowerCase() === 'a'
			? anchor
			: originalCreateElement(tagName)) as typeof document.createElement;

	vi.useFakeTimers();
	downloadCsv('"A","B"\r\n"1","2"', 'stock-2026-01-05.csv');

	expect(capturedBlob).toBeInstanceOf(Blob);
	expect(capturedBlob?.type).toBe('text/csv;charset=utf-8');
	await expect(capturedBlob!.text()).resolves.toBe(
		'\ufeff"A","B"\r\n"1","2"',
	);
	expect(anchor.getAttribute('download')).toBe('stock-2026-01-05.csv');
	expect(anchor.href).toContain('blob:test');
	expect(click).toHaveBeenCalledTimes(1);
	expect(revokeObjectURL).not.toHaveBeenCalled();

	vi.advanceTimersByTime(1000);
	expect(revokeObjectURL).toHaveBeenCalledWith('blob:test');
});
