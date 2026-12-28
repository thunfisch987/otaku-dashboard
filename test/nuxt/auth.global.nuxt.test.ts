import { beforeEach, expect, test, vi } from 'vitest';
import { ref } from 'vue';

type SessionState = {
	ready: { value: boolean };
	user: { value: { id: string } | null };
	waitForSession: ReturnType<typeof vi.fn>;
};

type Middleware = (
	to: { path: string },
	from: { path: string },
) => Promise<unknown>;

let authMiddleware: Middleware;
let navigateToMock: ReturnType<typeof vi.fn>;
let useUserSessionMock: ReturnType<typeof vi.fn>;

function mockSession(
	overrides: Partial<{
		ready: boolean;
		user: { id: string } | null;
		waitForSession: SessionState['waitForSession'];
	}> = {},
): SessionState {
	const state: SessionState = {
		ready: ref(overrides.ready ?? true),
		user: ref(overrides.user ?? null),
		waitForSession:
			overrides.waitForSession ?? vi.fn(async () => undefined),
	};
	useUserSessionMock.mockReturnValue(state);
	return state;
}

function route(path: string) {
	return { path, fullPath: path, name: undefined, params: {} };
}

beforeEach(async () => {
	vi.resetModules();
	navigateToMock = vi.fn();
	useUserSessionMock = vi.fn();
	vi.stubGlobal('navigateTo', navigateToMock);
	vi.stubGlobal('useUserSession', useUserSessionMock);
	vi.stubGlobal(
		'defineNuxtRouteMiddleware',
		(middleware: Middleware) => middleware,
	);
	authMiddleware = (await import('../../app/middleware/auth.global'))
		.default as unknown as Middleware;
});

test('root redirects signed-in operators and leaves everyone else on sign-in', async () => {
	mockSession({ ready: true, user: { id: 'operator' } });
	await authMiddleware(route('/'), route('/'));
	expect(navigateToMock).toHaveBeenCalledWith('/dash/dashboard', {
		replace: true,
	});

	navigateToMock.mockReset();
	mockSession({ ready: true, user: null });
	await authMiddleware(route('/'), route('/'));
	expect(navigateToMock).not.toHaveBeenCalled();

	mockSession({ ready: false, user: null });
	await authMiddleware(route('/'), route('/'));
	expect(navigateToMock).not.toHaveBeenCalled();
});

test('public routes bypass the session guard', async () => {
	for (const path of ['/auth/error', '/privacy', '/preorder/demo-slug']) {
		await authMiddleware(route(path), route('/'));
	}
	expect(useUserSessionMock).not.toHaveBeenCalled();
	expect(navigateToMock).not.toHaveBeenCalled();
});

test('operator routes wait for an unresolved session before deciding', async () => {
	const session = mockSession({ ready: false, user: null });
	session.waitForSession.mockImplementation(async () => {
		session.user.value = { id: 'operator' };
	});

	await authMiddleware(route('/dash/dashboard'), route('/'));
	expect(session.waitForSession).toHaveBeenCalledTimes(1);
	expect(navigateToMock).not.toHaveBeenCalled();
});

test('operator routes send signed-out visitors back to sign-in', async () => {
	const waitForSession = vi.fn(async () => undefined);
	mockSession({ ready: false, user: null, waitForSession });

	await authMiddleware(route('/dash/inventory'), route('/'));
	expect(waitForSession).toHaveBeenCalledTimes(1);
	expect(navigateToMock).toHaveBeenCalledWith('/');

	navigateToMock.mockReset();
	useUserSessionMock.mockClear();
	const readySignedOut = mockSession({ ready: true, user: null });
	await authMiddleware(route('/dash/forms'), route('/'));
	expect(readySignedOut.waitForSession).not.toHaveBeenCalled();
	expect(navigateToMock).toHaveBeenCalledWith('/');

	navigateToMock.mockReset();
	mockSession({ ready: true, user: { id: 'operator' } });
	await authMiddleware(route('/dash/transactions'), route('/'));
	expect(navigateToMock).not.toHaveBeenCalled();
});
