/// <reference types="vite/client" />

// Every Convex function module, loaded lazily by convex-test. Tests, setup
// files, and declaration files are not part of the function module tree.
export const modules = import.meta.glob([
	'./**/*.{ts,js}',
	'!./**/*.test.ts',
	'!./**/*.d.ts',
	'!./test.setup.ts',
]);
