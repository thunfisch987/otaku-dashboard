import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import {
	computed,
	createApp,
	defineComponent,
	h,
	nextTick,
	ref,
	watch,
	type Component,
} from 'vue';
import DeleteProductModal from '../../app/components/Inventory/Toolbar/DeleteProductModal.vue';

const product = {
	_id: 'p1',
	productname: 'Onigiri',
	price: 3,
	category: 'onigiri',
	supplier: 'Otaku',
	amount: 5,
	picture: '',
	updatedAt: 1,
};

const authLoading = ref(false);
const authAuthenticated = ref(false);
const mutationError = ref<unknown>(null);
const mutationPending = ref(false);
const mutate = vi.fn();

const tableState = {
	tableApi: {
		getFilteredSelectedRowModel: () => ({ rows: [{ original: product }] }),
		toggleAllRowsSelected: vi.fn(),
	},
	tableRef: ref<HTMLTableElement | null>(null),
};

vi.stubGlobal('ref', ref);
vi.stubGlobal('computed', computed);
vi.stubGlobal('watch', watch);
vi.stubGlobal('useState', () => ref(tableState));
vi.stubGlobal('useAppConvexAuth', () => ({
	isLoading: authLoading,
	isAuthenticated: authAuthenticated,
}));
vi.stubGlobal('useConvexMutation', () => ({
	mutate,
	isPending: mutationPending,
	error: mutationError,
}));

const UButton = defineComponent({
	name: 'UButton',
	props: {
		label: { type: String, default: undefined },
		disabled: { type: Boolean, default: false },
		loading: { type: Boolean, default: false },
		color: { type: String, default: undefined },
		variant: { type: String, default: undefined },
	},
	emits: ['click'],
	setup(props, { emit, slots }) {
		return () =>
			h(
				'button',
				{
					type: 'button',
					disabled: props.disabled,
					onClick: () => emit('click'),
				},
				props.label ?? slots.default?.(),
			);
	},
});

const UAlert = defineComponent({
	name: 'UAlert',
	props: {
		title: { type: String, default: '' },
		description: { type: String, default: '' },
		color: { type: String, default: undefined },
		icon: { type: String, default: undefined },
	},
	setup(props) {
		return () =>
			h(
				'div',
				{ 'data-testid': 'alert' },
				`${props.title} ${props.description}`,
			);
	},
});

const UModal = defineComponent({
	name: 'UModal',
	props: {
		open: { type: Boolean, default: false },
		title: { type: String, default: '' },
		description: { type: String, default: '' },
		dismissible: { type: Boolean, default: true },
		close: { type: Boolean, default: true },
		ui: { type: Object, default: undefined },
	},
	emits: ['update:open'],
	setup(props, { emit, slots }) {
		return () =>
			h('div', [
				h(
					'div',
					{
						'data-testid': 'modal-trigger',
						onClick: () => emit('update:open', true),
					},
					slots.default?.(),
				),
				props.open
					? h('div', { 'data-testid': 'modal' }, [
							props.close
								? h(
										'button',
										{
											type: 'button',
											'data-testid': 'modal-close',
											onClick: () =>
												emit('update:open', false),
										},
										'Close',
									)
								: null,
							h(
								'div',
								{ 'data-testid': 'modal-body' },
								slots.body?.(),
							),
							h(
								'div',
								{ 'data-testid': 'modal-footer' },
								slots.footer?.(),
							),
						])
					: null,
			]);
	},
});

const stubs: Record<string, Component> = { UButton, UAlert, UModal };

let unmount: (() => void) | undefined;

function mount() {
	const app = createApp(DeleteProductModal);
	for (const [name, stub] of Object.entries(stubs)) {
		app.component(name, stub);
	}
	const root = document.createElement('div');
	document.body.appendChild(root);
	app.mount(root);
	unmount = () => {
		app.unmount();
		root.remove();
	};
	return root;
}

async function flush() {
	await nextTick();
	await Promise.resolve();
	await nextTick();
}

function buttonByText(root: HTMLElement, text: string) {
	return Array.from(root.querySelectorAll('button')).find(
		(button) => button.textContent?.trim() === text,
	);
}

beforeEach(() => {
	mutationError.value = null;
	mutationPending.value = false;
	mutate.mockReset();
	authLoading.value = false;
	authAuthenticated.value = true;
});

afterEach(() => {
	unmount?.();
	unmount = undefined;
});

test('delete failure stays in the modal body and clears when the modal is reopened', async () => {
	const explanation =
		'Onigiri is used on preorder forms (Demo Matsuri) and cannot be deleted. No selected products were deleted.';
	const redactedError = Object.assign(
		new Error(
			'[CONVEX M(products:removeMany)] [Request ID: abc] Server Error\n  Called by client',
		),
		{ data: explanation },
	);
	mutate.mockImplementation(async () => {
		mutationError.value = redactedError;
		throw redactedError;
	});
	const root = mount();

	root.querySelector<HTMLElement>('[data-testid="modal-trigger"]')?.click();
	await flush();
	expect(root.querySelector('[data-testid="modal"]')).not.toBeNull();

	buttonByText(root, 'Confirm')?.click();
	await flush();
	expect(root.querySelector('[data-testid="modal"]')).not.toBeNull();
	expect(
		root.querySelector('[data-testid="modal-body"] [data-testid="alert"]')
			?.textContent,
	).toContain(explanation);
	expect(
		root.querySelector(
			'[data-testid="modal-footer"] [data-testid="alert"]',
		),
	).toBeNull();

	buttonByText(root, 'Cancel')?.click();
	await flush();
	expect(mutationError.value).toBeNull();
	expect(root.querySelector('[data-testid="modal"]')).toBeNull();

	root.querySelector<HTMLElement>('[data-testid="modal-trigger"]')?.click();
	await flush();
	expect(root.querySelector('[data-testid="modal"]')).not.toBeNull();
	expect(root.querySelector('[data-testid="alert"]')).toBeNull();
});

test('pending delete hides the modal close button and disables Cancel', async () => {
	const root = mount();
	root.querySelector<HTMLElement>('[data-testid="modal-trigger"]')?.click();
	await flush();
	expect(root.querySelector('[data-testid="modal-close"]')).not.toBeNull();

	mutationPending.value = true;
	await flush();
	expect(root.querySelector('[data-testid="modal"]')).not.toBeNull();
	expect(root.querySelector('[data-testid="modal-close"]')).toBeNull();
	expect(buttonByText(root, 'Cancel')?.hasAttribute('disabled')).toBe(true);
});
