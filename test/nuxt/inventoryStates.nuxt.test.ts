import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import {
	computed,
	createApp,
	defineComponent,
	h,
	nextTick,
	onBeforeUnmount,
	reactive,
	ref,
	useTemplateRef,
	watch,
	type Component,
	type Ref,
} from 'vue';
import Table from '../../app/components/Inventory/Table.vue';
import Toolbar from '../../app/components/Inventory/Toolbar/Toolbar.vue';
import SelectedCount from '../../app/components/Inventory/SelectedCount.vue';
import CreateProductModal from '../../app/components/Inventory/Toolbar/CreateProductModal.vue';

vi.mock('../../app/components/Inventory/columns', () => ({
	createColumns: () => [],
}));

const stateStore = new Map<string, Ref<unknown>>();
function useState<T>(key: string, init?: () => T): Ref<T> {
	if (!stateStore.has(key)) {
		stateStore.set(key, ref(init ? init() : undefined));
	}
	return stateStore.get(key) as Ref<T>;
}

const authLoading = ref(false);
const authAuthenticated = ref(false);
const toast = { add: vi.fn(), promise: vi.fn() };
const paginated = {
	data: ref<unknown>([]),
	isPending: ref(false),
	error: ref<unknown>(null),
	isDone: ref(false),
	isLoadingMore: ref(false),
	loadMore: vi.fn(),
	suspense: vi.fn(() => Promise.resolve()),
};
function resetPaginated(
	state: Partial<{
		data: unknown;
		isPending: boolean;
		error: unknown;
		isDone: boolean;
		isLoadingMore: boolean;
	}> = {},
) {
	paginated.data.value = state.data ?? [];
	paginated.isPending.value = state.isPending ?? false;
	paginated.error.value = state.error ?? null;
	paginated.isDone.value = state.isDone ?? false;
	paginated.isLoadingMore.value = state.isLoadingMore ?? false;
	paginated.loadMore.mockReset();
	paginated.suspense.mockReset();
}

function mutationStub() {
	return {
		mutate: vi.fn(async () => undefined),
		isPending: ref(false),
		error: ref<unknown>(null),
	};
}

function queryStub() {
	return {
		data: ref<unknown>(undefined),
		isPending: ref(false),
		error: ref<unknown>(null),
	};
}

function createTableApi(getRows: () => unknown[]) {
	const facetMap = new Map<string, number>();
	const columns = new Map(
		['supplier', 'category', 'amount'].map((id) => [
			id,
			{
				getFacetedUniqueValues: () => facetMap,
				setFilterValue: vi.fn(),
				getFilterValue: () => undefined,
				toggleVisibility: vi.fn(),
			},
		]),
	);
	const rows = () =>
		getRows().map((original) => ({
			original,
			getIsSelected: () => false,
		}));
	return {
		getColumn: (id: string) => columns.get(id),
		getAllColumns: () => [],
		getCoreRowModel: () => ({ rows: rows() }),
		getFilteredRowModel: () => ({ rows: rows() }),
		getFilteredSelectedRowModel: () => ({ rows: [] }),
		getState: () => ({ pagination: { pageIndex: 0, pageSize: 200 } }),
		setSorting: vi.fn(),
		setPageIndex: vi.fn(),
		setPageSize: vi.fn(),
	};
}

let filteredRowsOverride: unknown[] | null = null;
const stateful = ref<unknown>(undefined);
vi.stubGlobal('ref', ref);
vi.stubGlobal('reactive', reactive);
vi.stubGlobal('computed', computed);
vi.stubGlobal('watch', watch);
vi.stubGlobal('onBeforeUnmount', onBeforeUnmount);
vi.stubGlobal('useTemplateRef', useTemplateRef);
vi.stubGlobal('useState', useState);
vi.stubGlobal('useToast', () => toast);
vi.stubGlobal('useAppConvexAuth', () => ({
	isLoading: authLoading,
	isAuthenticated: authAuthenticated,
}));
vi.stubGlobal('useConvexPaginatedQuery', () => paginated);
vi.stubGlobal('useConvexMutation', () => mutationStub());
vi.stubGlobal('useConvexQuery', () => queryStub());
vi.stubGlobal('useIsMobileTable', () => stateful);
vi.stubGlobal('useMobileTableVariant', () => computed(() => 'compact'));
vi.stubGlobal('inventoryMobileVariants', ['priority', 'cards', 'compact']);

const UButton = defineComponent({
	name: 'UButton',
	props: {
		label: { type: String, default: undefined },
		disabled: { type: Boolean, default: false },
		loading: { type: Boolean, default: false },
		title: { type: String, default: undefined },
		icon: { type: String, default: undefined },
		variant: { type: String, default: undefined },
		color: { type: String, default: undefined },
		leading: { type: Boolean, default: false },
		trailing: { type: String, default: undefined },
	},
	setup(props, { slots }) {
		return () =>
			h(
				'button',
				{
					type: 'button',
					disabled: props.disabled,
					title: props.title,
					'data-icon': props.icon,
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
				`${props.title}${props.description ? ` ${props.description}` : ''}`,
			);
	},
});

const UTable = defineComponent({
	name: 'UTable',
	props: {
		data: { type: Array, default: () => [] },
		columns: { type: Array, default: () => [] },
		loading: { type: Boolean, default: false },
	},
	setup(props, { expose }) {
		const tableApi = createTableApi(
			() => filteredRowsOverride ?? ((props.data ?? []) as unknown[]),
		);
		expose({ tableApi });
		return () => h('div', { 'data-testid': 'inventory-table' });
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
	setup(props, { slots }) {
		return () => h('div', { 'data-testid': 'modal' }, slots.default?.());
	},
});

const UDropdownMenu = defineComponent({
	name: 'UDropdownMenu',
	props: {
		items: { type: Array, default: () => [] },
		content: { type: Object, default: undefined },
	},
	setup(_props, { slots }) {
		return () => h('div', slots.default?.());
	},
});

const USelect = defineComponent({
	name: 'USelect',
	props: {
		modelValue: { type: String, default: '' },
		items: { type: Array, default: () => [] },
	},
	emits: ['update:modelValue'],
	setup(props) {
		return () =>
			h(
				'div',
				{ 'data-testid': 'select' },
				(props.items as { label: string }[])
					.map((item) => item.label)
					.join(' | '),
			);
	},
});

const UInput = defineComponent({
	name: 'UInput',
	props: {
		modelValue: { type: String, default: '' },
	},
	emits: ['update:modelValue'],
	setup(props, { emit }) {
		return () =>
			h('input', {
				value: props.modelValue,
				onInput: (event: Event) =>
					emit(
						'update:modelValue',
						(event.target as HTMLInputElement).value,
					),
			});
	},
});

const UOther = defineComponent({
	name: 'UOther',
	setup(_props, { slots }) {
		return () => h('div', slots.default?.());
	},
});

const LazyInventoryToolbar = defineComponent({
	name: 'LazyInventoryToolbar',
	props: {
		countsReady: { type: Boolean, default: false },
		countsPartial: { type: Boolean, default: false },
	},
	setup(props) {
		return () =>
			h('div', {
				'data-testid': 'toolbar',
				'data-counts-ready': String(props.countsReady),
				'data-counts-partial': String(props.countsPartial),
			});
	},
});

const LazyInventorySelectedCount = defineComponent({
	name: 'LazyInventorySelectedCount',
	props: { countsPartial: { type: Boolean, default: false } },
	setup(props) {
		return () =>
			h('div', {
				'data-testid': 'selected-count',
				'data-counts-partial': String(props.countsPartial),
			});
	},
});

const stubs: Record<string, Component> = {
	UButton,
	UAlert,
	UTable,
	UModal,
	UDropdownMenu,
	USelect,
	UInput,
	UProgress: UOther,
	UIcon: UOther,
	ULink: UOther,
	LazyInventoryToolbar,
	LazyInventorySelectedCount,
	LazyInventoryPagination: {
		name: 'LazyInventoryPagination',
		setup: () => () => null,
	},
	LazyInventoryEditProductModal: {
		name: 'LazyInventoryEditProductModal',
		setup: () => () => null,
	},
	InventoryMobileList: {
		name: 'InventoryMobileList',
		setup: () => () => null,
	},
};

const mounted: { root: HTMLElement; unmount: () => void }[] = [];

function mount(
	component: Component,
	props: Record<string, unknown> = {},
): { root: HTMLElement; unmount: () => void } {
	const app = createApp(component, props);
	for (const [name, stub] of Object.entries(stubs)) {
		app.component(name, stub);
	}
	const root = document.createElement('div');
	document.body.appendChild(root);
	app.mount(root);
	const entry = {
		root,
		unmount: () => {
			app.unmount();
			root.remove();
		},
	};
	mounted.push(entry);
	return entry;
}

function createFakeTable({
	filteredRows = [],
	selectedRows = [],
	facets = {
		HDJ: 1,
		Otaku: 2,
		onigiri: 1,
		food: 2,
		snacks: 0,
		other: 1,
	},
}: {
	filteredRows?: unknown[];
	selectedRows?: unknown[];
	facets?: Record<string, number>;
} = {}) {
	const facetMap = new Map(Object.entries(facets));
	const columns = new Map(
		['supplier', 'category', 'amount'].map((id) => [
			id,
			{
				getFacetedUniqueValues: () => facetMap,
				setFilterValue: vi.fn(),
			},
		]),
	);
	return {
		tableApi: {
			...createTableApi(() => filteredRows),
			getColumn: (id: string) => columns.get(id),
			getAllColumns: () => [],
			getFilteredSelectedRowModel: () => ({
				rows: selectedRows.map((original) => ({ original })),
			}),
			getFilteredRowModel: () => ({
				rows: filteredRows.map((original) => ({ original })),
			}),
		},
	};
}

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

beforeEach(() => {
	stateStore.clear();
	filteredRowsOverride = null;
	authLoading.value = false;
	authAuthenticated.value = false;
	toast.add.mockReset();
	toast.promise.mockReset();
	resetPaginated();
});

afterEach(() => {
	for (const entry of mounted.splice(0)) entry.unmount();
});

test('signed-out inventory hides the table and empty state, shows the connection panel, and disables exports', async () => {
	resetPaginated({ data: [], isPending: false, isDone: false, error: null });
	const { root } = mount(Table);
	await nextTick();

	expect(root.textContent).not.toContain('No products yet');
	expect(root.textContent).toContain(
		'You are not connected to inventory data',
	);
	expect(root.textContent).toContain(
		'Sign in again to load and manage products.',
	);
	expect(root.querySelector('[data-testid="inventory-table"]')).toBeNull();
	expect(
		root
			.querySelector('[data-testid="toolbar"]')
			?.getAttribute('data-counts-ready'),
	).toBe('false');
	expect(
		root
			.querySelector('[data-testid="toolbar"]')
			?.getAttribute('data-counts-partial'),
	).toBe('false');
	const exportButtons = Array.from(root.querySelectorAll('button')).filter(
		(button) => button.textContent?.trim().startsWith('Export'),
	);
	expect(exportButtons.length).toBeGreaterThan(0);
	for (const button of exportButtons) {
		expect(button.disabled).toBe(true);
	}
});

test('auth loading shows a waiting panel instead of the empty state', async () => {
	authLoading.value = true;
	resetPaginated({ data: [], isPending: false, isDone: false, error: null });
	const { root } = mount(Table);
	await nextTick();

	expect(root.textContent).toContain('Waiting for sign-in…');
	expect(root.textContent).not.toContain('No products yet');
	expect(root.querySelector('[data-testid="inventory-table"]')).toBeNull();
});

test('authenticated inventory shows loading and empty states distinctly', async () => {
	authAuthenticated.value = true;
	resetPaginated({ data: [], isPending: true, isDone: false, error: null });
	const loading = mount(Table);
	await nextTick();
	expect(loading.root.textContent).not.toContain('No products yet');
	expect(
		loading.root.querySelector('[data-testid="inventory-table"]'),
	).not.toBeNull();
	expect(
		loading.root.querySelector('[data-testid="selected-count"]'),
	).toBeNull();
	loading.unmount();
	mounted.pop();

	resetPaginated({ data: [], isPending: false, isDone: true, error: null });
	const empty = mount(Table);
	await nextTick();
	expect(empty.root.textContent).toContain('No products yet');
	expect(empty.root.querySelector('[data-testid="alert"]')).toBeNull();
	expect(
		empty.root.querySelector('[data-testid="inventory-table"]'),
	).toBeNull();
});

test('product load errors hide the empty state and show the error panel', async () => {
	authAuthenticated.value = true;
	resetPaginated({
		data: [],
		isPending: false,
		isDone: false,
		error: new Error('offline'),
	});
	const { root } = mount(Table);
	await nextTick();

	expect(root.textContent).toContain('Product data could not be loaded');
	expect(root.textContent).not.toContain('No products yet');
	expect(root.querySelector('[data-testid="inventory-table"]')).toBeNull();
});

test('partial paginated inventory marks toolbar and selected counts as loaded so far', async () => {
	authAuthenticated.value = true;
	resetPaginated({
		data: [product],
		isPending: false,
		isDone: false,
		error: null,
	});
	const { root } = mount(Table);
	await nextTick();

	expect(
		root
			.querySelector('[data-testid="toolbar"]')
			?.getAttribute('data-counts-ready'),
	).toBe('true');
	expect(
		root
			.querySelector('[data-testid="toolbar"]')
			?.getAttribute('data-counts-partial'),
	).toBe('true');
	expect(
		root
			.querySelector('[data-testid="selected-count"]')
			?.getAttribute('data-counts-partial'),
	).toBe('true');
	expect(root.textContent).toContain('Load more products');
});

test('partial inventory with no filter matches shows a loaded-only message', async () => {
	authAuthenticated.value = true;
	filteredRowsOverride = [];
	resetPaginated({
		data: [product],
		isPending: false,
		isDone: false,
		error: null,
	});
	const { root } = mount(Table);
	await nextTick();

	expect(root.textContent).toContain(
		'No loaded products match these filters',
	);
	expect(root.textContent).toContain(
		'More products may match. Load more products or adjust the search and filters.',
	);
	expect(root.textContent).not.toContain('No products match these filters');
});

test('facet counts and selected count show a plus marker while more pages remain', async () => {
	stateStore.set(
		'table',
		ref(
			createFakeTable({
				filteredRows: [product],
				selectedRows: [product],
			}),
		),
	);
	const toolbar = mount(Toolbar, {
		countsReady: true,
		countsPartial: true,
	});
	await nextTick();
	expect(toolbar.root.textContent).toContain('HDJ (1+)');
	expect(toolbar.root.textContent).toContain('Otaku (2+)');
	expect(toolbar.root.textContent).toContain('Onigiri (1+)');
	toolbar.unmount();
	mounted.pop();

	const loadingToolbar = mount(Toolbar, { countsReady: false });
	await nextTick();
	expect(loadingToolbar.root.textContent).toContain('HDJ');
	expect(loadingToolbar.root.textContent).toContain('Onigiri');
	expect(loadingToolbar.root.textContent).not.toContain('(0)');
	loadingToolbar.unmount();
	mounted.pop();

	const partial = mount(SelectedCount, { countsPartial: true });
	await nextTick();
	expect(partial.root.textContent).toContain('1 selected of 1+ products.');
	expect(partial.root.textContent).toContain(
		'Counts cover products loaded so far.',
	);
	partial.unmount();
	mounted.pop();

	const complete = mount(SelectedCount, { countsPartial: false });
	await nextTick();
	expect(complete.root.textContent).toContain('1 selected of 1 products.');
	expect(complete.root.textContent).not.toContain(
		'Counts cover products loaded so far.',
	);
});

test('create product action is disabled until Convex auth is ready', async () => {
	const signedOut = mount(CreateProductModal);
	await nextTick();
	const signedOutButton = signedOut.root.querySelector(
		'#createProductButton',
	) as HTMLButtonElement | null;
	expect(signedOutButton).not.toBeNull();
	expect(signedOutButton!.disabled).toBe(true);
	signedOut.unmount();
	mounted.pop();

	authAuthenticated.value = true;
	const signedIn = mount(CreateProductModal);
	await nextTick();
	const signedInButton = signedIn.root.querySelector(
		'#createProductButton',
	) as HTMLButtonElement | null;
	expect(signedInButton).not.toBeNull();
	expect(signedInButton!.disabled).toBe(false);
});
