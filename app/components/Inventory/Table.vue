<template>
	<div>
		<div class="flex w-full flex-col gap-4 pb-4">
			<LazyInventoryToolbar />
			<div
				class="max-w-full overflow-x-auto rounded-lg border border-default"
				:class="mobileVariant === 'priority' ? '' : 'max-md:hidden'"
			>
				<UTable
					ref="table"
					v-model:pagination="pagination"
					v-model:column-visibility="columnVisibility"
					v-model:global-filter="globalFilter"
					:data="tableProducts"
					:columns="columns"
					:loading="pendingos || convexAuthLoading"
					:pagination-options="{
						getPaginationRowModel: getPaginationRowModel(),
					}"
					:faceted-options="{
						getFacetedRowModel: getFacetedRowModel(),
						getFacetedUniqueValues: getFacetedUniqueValues(),
					}"
					class="min-w-0 md:min-w-[42rem]"
				/>
			</div>
			<ul
				v-if="!isMobileViewport && mobileVariant !== 'priority'"
				class="space-y-3 md:hidden"
				aria-hidden="true"
			>
				<li
					v-for="placeholder in 3"
					:key="placeholder"
					class="h-28 animate-pulse rounded-lg border border-default bg-elevated"
				/>
			</ul>
			<InventoryMobileList
				v-if="isMobileViewport && mobileVariant !== 'priority'"
				:rows="mobileRows"
				:table-api="table?.tableApi"
				:variant="mobileListVariant"
				:loading="pendingos || convexAuthLoading"
				@delete="askDeleteProduct"
			/>
			<UModal
				v-model:open="rowDeleteOpen"
				title="Delete product"
				:description="rowDeleteDescription"
				:dismissible="!rowDeletePending"
				:ui="{ footer: 'justify-end' }"
			>
				<template #body>
					<UAlert
						v-if="rowDeleteError"
						title="Could not delete product"
						:description="rowDeleteErrorMessage"
						color="error"
						icon="i-lucide-circle-alert"
					/>
				</template>
				<template #footer>
					<UButton
						label="Cancel"
						color="neutral"
						variant="outline"
						:disabled="rowDeletePending"
						@click="rowDeleteOpen = false"
					/>
					<UButton
						label="Delete product"
						color="error"
						:loading="rowDeletePending"
						:disabled="rowDeletePending"
						@click="confirmRowDelete"
					/>
				</template>
			</UModal>
			<div
				v-if="
					!pendingos &&
					!productsError &&
					parsedAllProducts.success &&
					tableProducts.length === 0
				"
				class="rounded-xl border border-dashed border-default p-6 text-center"
			>
				<UIcon
					name="i-lucide-package-open"
					class="mx-auto size-8 text-muted"
				/>
				<p class="mt-2 font-medium">No products yet</p>
				<p class="mt-1 text-sm text-muted">
					Create a product to start tracking stock.
				</p>
			</div>
			<div
				v-else-if="
					!pendingos &&
					tableProducts.length > 0 &&
					filteredProductCount === 0
				"
				class="rounded-xl border border-dashed border-default p-6 text-center"
			>
				<UIcon
					name="i-lucide-search-x"
					class="mx-auto size-8 text-muted"
				/>
				<p class="mt-2 font-medium">No products match these filters</p>
				<p class="mt-1 text-sm text-muted">
					Clear the search or choose a different category, stock, or
					supplier filter.
				</p>
			</div>
			<div
				v-if="
					convexAuthenticated &&
					!pendingos &&
					!productsError &&
					!productsDone
				"
				class="flex justify-center py-4"
			>
				<UButton
					variant="subtle"
					icon="i-lucide-chevrons-down"
					:loading="loadingMoreProducts"
					:disabled="loadingMoreProducts"
					@click="() => loadMoreProducts()"
				>
					Load more products
				</UButton>
			</div>
			<div
				v-if="convexAuthLoading"
				class="px-4 py-3.5 border-t border-accented text-sm text-muted"
			>
				Waiting for sign-in…
			</div>
			<div
				v-else-if="!convexAuthenticated"
				class="px-4 py-3.5 border-t border-accented text-sm text-muted"
			>
				Not connected to inventory data. Please sign in again.
			</div>
			<div
				v-else-if="!pendingos && productsError"
				class="px-4 py-3.5 border-t border-error text-sm text-error"
			>
				Could not load product data. Check your connection and try
				again.
			</div>
			<div
				v-else-if="!pendingos && !parsedAllProducts.success"
				class="px-4 py-3.5 border-t border-error text-sm text-error"
			>
				Could not read product data. Please refresh or contact support.
			</div>
			<LazyInventorySelectedCount />
			<LazyInventoryPagination
				v-if="
					table?.tableApi!.getFilteredRowModel()!.rows!.length! >= 5
				"
			/>
			<LazyInventoryEditProductModal />
			<div class="flex flex-wrap gap-2">
				<UDropdownMenu
					v-model:open="exportAllOpen"
					:items="itemsAll"
				>
					<UButton
						variant="outline"
						leading
						:disabled="exporting || !exportsReady"
						:loading="exporting && exportingOption === 'all'"
						:title="exportsReady ? '' : exportNotReadyTitle"
						:icon="
							exportAllOpen
								? 'i-lucide-chevron-up'
								: 'i-lucide-chevron-down'
						"
						class="min-h-11"
					>
						Export all
					</UButton>
				</UDropdownMenu>
				<UDropdownMenu
					v-model:open="exportFilteredOpen"
					:items="itemsFiltered"
				>
					<UButton
						variant="outline"
						leading
						:disabled="
							!exportsReady || !exportFilteredEnabled || exporting
						"
						:loading="exporting && exportingOption === 'filtered'"
						:title="
							!exportsReady
								? exportNotReadyTitle
								: !exportFilteredEnabled
									? 'Apply a filter first'
									: ''
						"
						:icon="exportFilteredEnabledIcon"
						class="min-h-11"
					>
						Export filtered
					</UButton>
				</UDropdownMenu>
				<UDropdownMenu
					v-model:open="exportSelectedOpen"
					:items="itemsSelected"
				>
					<UButton
						variant="outline"
						leading
						:disabled="
							!exportsReady ||
							selectedRowCount === 0 ||
							productRowCount === 0 ||
							exporting
						"
						:loading="exporting && exportingOption === 'selected'"
						:title="
							!exportsReady
								? exportNotReadyTitle
								: selectedRowCount === 0 ||
									  productRowCount === 0
									? 'Select at least one product first'
									: ''
						"
						:icon="
							selectedRowCount === 0
								? 'i-lucide-x'
								: exportSelectedOpen
									? 'i-lucide-chevron-up'
									: 'i-lucide-chevron-down'
						"
						class="min-h-11"
					>
						Export selected
					</UButton>
				</UDropdownMenu>
			</div>
		</div>
	</div>
</template>

<script setup lang="ts">
import { productArraySchema, type ProductSchema } from './types';
import {
	getPaginationRowModel,
	getFacetedRowModel,
	getFacetedUniqueValues,
} from '@tanstack/vue-table';
import { createColumns } from './columns';
import type { DropdownMenuItem } from '@nuxt/ui';
import type { Table } from '@tanstack/vue-table';
import { api } from '#convex/api';
import type { Id } from '~~/convex/_generated/dataModel';
import { formatCurrency } from '~/utils/currency';

function csvCell(value: unknown) {
	let text = String(value ?? '');
	if (/^[=+@\-\t\r]/.test(text)) text = `'${text}`;
	return `"${text.replaceAll('"', '""')}"`;
}

// Money columns are exported in the same German notation the operator sees.
const stockCsvCurrencyKeys = new Set(['price', 'helperPrice', 'supplyCost']);

function stockCsvValue(key: string, value: unknown) {
	return stockCsvCurrencyKeys.has(key) && typeof value === 'number'
		? formatCurrency(value)
		: value;
}

// Fixed CSV column order so exports stay comparable between runs. Optional
// fields (picture, helperPrice, supplyCost) only appear when at least one
// exported product has a value, and any future field is appended after these.
const stockCsvColumnOrder = [
	'productname',
	'price',
	'category',
	'supplier',
	'amount',
	'picture',
	'helperPrice',
	'supplyCost',
	'_id',
] as const;
const stockCsvColumnKeys = new Set<string>(stockCsvColumnOrder);

function formatDateInput(date: Date) {
	const year = date.getFullYear();
	const month = String(date.getMonth() + 1).padStart(2, '0');
	const day = String(date.getDate()).padStart(2, '0');
	return `${year}-${month}-${day}`;
}

const toast = useToast();

const exportAllOpen = useState('exportAllOpen', () => false);
const exportFilteredOpen = useState('exportFilteredOpen', () => false);
const exportSelectedOpen = useState('exportSelectedOpen', () => false);

const table = useState<{
	tableApi: Table<ProductSchema>;
	tableRef: Ref<HTMLTableElement | null>;
} | null>('table');

const rowDeleteOpen = ref(false);
const rowDeleteTarget = ref<ProductSchema | null>(null);
const {
	mutate: removeProduct,
	isPending: rowDeletePending,
	error: rowDeleteError,
} = useConvexMutation(api.products.remove);
const rowDeleteDescription = computed(() => {
	const product = rowDeleteTarget.value;
	return product
		? `This will permanently delete ${product.productname} and its ${product.amount} ${product.amount === 1 ? 'unit' : 'units'} of stock.`
		: '';
});
const rowDeleteErrorMessage = computed(() =>
	rowDeleteError.value instanceof Error
		? rowDeleteError.value.message
		: 'Check your connection and try again.',
);

function askDeleteProduct(product: ProductSchema) {
	rowDeleteError.value = null;
	rowDeleteTarget.value = product;
	rowDeleteOpen.value = true;
}

async function confirmRowDelete() {
	const product = rowDeleteTarget.value;
	if (!product || rowDeletePending.value) return;
	rowDeleteError.value = null;
	try {
		await removeProduct({ id: product._id as Id<'products'> });
		rowDeleteOpen.value = false;
		rowDeleteTarget.value = null;
	} catch {
		// Keep the confirmation open so the operator can read the error and retry.
	}
}

const columns = createColumns({ deleteProduct: askDeleteProduct });

const isMobileViewport = useIsMobileTable();
const mobileVariant = useMobileTableVariant(inventoryMobileVariants, 'compact');
const mobileListVariant = computed<'cards' | 'compact'>(() =>
	mobileVariant.value === 'compact' ? 'compact' : 'cards',
);
// Same sorted, filtered, paginated rows the table renders. Reading the row
// model inside a computed keeps this in sync with toolbar filters, sorting,
// and page changes without a second TanStack table instance.
const mobileRows = computed(
	() => table.value?.tableApi?.getRowModel().rows ?? [],
);

const productRowCount = computed(
	() => table.value?.tableApi.getCoreRowModel().rows.length ?? 0,
);
const selectedRowCount = computed(
	() => table.value?.tableApi.getFilteredSelectedRowModel().rows.length ?? 0,
);
const exporting = ref(false);
const exportingOption = ref<'all' | 'filtered' | 'selected' | null>(null);
const STOCK_PAGE_SIZE = 200;
const STOCK_PAGE_TIMEOUT_MS = 20_000;
const STOCK_PAGE_RETRIES = 2;

const pagination = useState('pagination', () => ({
	pageIndex: 0,
	pageSize: 200,
}));

const columnVisibility = ref({
	_id: false,
});
const globalFilter = useState<string>('globalFilter', () => '');

const facetedSelectValue = useState('facetedSelectValue');
const stockFilter = useState('inventoryStockFilter', () => 'all');

const exportFilteredEnabled = computed((): boolean => {
	if (
		!table.value ||
		table.value.tableApi.getCoreRowModel().rows.length === 0
	) {
		return false;
	} else {
		if (
			globalFilter.value !== '' ||
			table.value?.tableApi.getColumn('category')?.getFilterValue() !==
				undefined ||
			table.value?.tableApi.getColumn('supplier')?.getFilterValue() !==
				undefined ||
			table.value?.tableApi.getColumn('amount')?.getFilterValue() !==
				undefined
		) {
			return true;
		}
	}
	return false;
});

const exportFilteredEnabledIcon = computed((): string => {
	return !exportFilteredEnabled.value
		? 'i-lucide-x'
		: exportFilteredOpen.value
			? 'i-lucide-chevron-up'
			: 'i-lucide-chevron-down';
});

const itemsAll: DropdownMenuItem[] = [
	{
		label: 'csv',
		onSelect() {
			downloadFile('all');
		},
		icon: 'i-lucide-download',
	},
];

const itemsFiltered: DropdownMenuItem[] = [
	{
		label: 'csv',
		onSelect() {
			downloadFile('filtered');
		},
		icon: 'i-lucide-download',
	},
];

const itemsSelected: DropdownMenuItem[] = [
	{
		label: 'csv',
		onSelect() {
			downloadFile('selected');
		},
		icon: 'i-lucide-download',
	},
];

const { isLoading: convexAuthLoading, isAuthenticated: convexAuthenticated } =
	useAppConvexAuth();
const productsQueryArgs = computed(() =>
	convexAuthLoading.value || !convexAuthenticated.value ? 'skip' : {},
);

function getMyRowModel(
	option: 'all' | 'filtered' | 'selected',
	table: Table<ProductSchema>,
) {
	switch (option) {
		case 'all':
			return table.getCoreRowModel().rows.map((row) => row.original);
		case 'filtered':
			return table.getFilteredRowModel().rows.map((row) => row.original);
		case 'selected':
			return table
				.getFilteredSelectedRowModel()
				.rows.map((row) => row.original);
	}
}

// The stock export waits on paginated query updates, so it can still be in
// flight when the table unmounts. Cancellation rejects that wait instead of
// leaving its timeout to restart the retry loop.
class StockExportCancelledError extends Error {
	constructor() {
		super('Stock export cancelled');
	}
}
// Watchers started from the export button live outside the setup effect
// scope, so they are stopped explicitly when the table unmounts.
const pendingProductPageStops = new Set<() => void>();
let cancelPendingProductPageWait: (() => void) | null = null;
let tableUnmounted = false;
onBeforeUnmount(() => {
	tableUnmounted = true;
	for (const stop of pendingProductPageStops) stop();
	pendingProductPageStops.clear();
	cancelPendingProductPageWait?.();
});

function productPageSettled(previousCount: number) {
	return () =>
		productsDone.value ||
		productsError.value !== null ||
		(productos.value?.length ?? 0) !== previousCount;
}

function waitForNextProductPage(previousCount: number) {
	return new Promise<void>((resolve, reject) => {
		const settled = productPageSettled(previousCount);
		if (settled()) {
			resolve();
			return;
		}
		const timeout: { handle?: ReturnType<typeof setTimeout> } = {};
		function finish() {
			stop();
			pendingProductPageStops.delete(stop);
			if (timeout.handle) clearTimeout(timeout.handle);
			cancelPendingProductPageWait = null;
		}
		const stop = watch([productos, productsDone, productsError], () => {
			if (!settled()) return;
			finish();
			resolve();
		});
		pendingProductPageStops.add(stop);
		cancelPendingProductPageWait = () => {
			finish();
			reject(new StockExportCancelledError());
		};
		timeout.handle = setTimeout(() => {
			finish();
			reject(
				new Error(
					'Product loading stopped before all stock records were loaded.',
				),
			);
		}, STOCK_PAGE_TIMEOUT_MS);
	});
}

async function loadAllProducts() {
	let retries = 0;
	while (!productsDone.value) {
		if (tableUnmounted) throw new StockExportCancelledError();
		if (productsError.value) throw productsError.value;
		const before = productos.value?.length ?? 0;
		const nextPage = waitForNextProductPage(before);
		// vue-convex returns false when the query is done, has an error, or a
		// page is already in flight; the awaited settle promise covers the
		// in-flight case, so the return value needs no separate handling.
		loadMoreProducts(STOCK_PAGE_SIZE);
		try {
			await nextPage;
			retries = 0;
		} catch (error) {
			if (error instanceof StockExportCancelledError) throw error;
			// A page that stalls can be a transient subscription gap. Retry a
			// bounded number of times before giving up.
			if (retries >= STOCK_PAGE_RETRIES) throw error;
			retries += 1;
		}
	}
	if (tableUnmounted) throw new StockExportCancelledError();
	if (productsError.value) throw productsError.value;
}

async function downloadFile(option: 'all' | 'filtered' | 'selected') {
	if (!table.value || exporting.value || !exportsReady.value) return;
	exporting.value = true;
	exportingOption.value = option;
	try {
		await loadAllProducts();
		if (tableUnmounted) throw new StockExportCancelledError();

		const tableApi = table.value.tableApi;
		const rows = getMyRowModel(option, tableApi);
		const [firstRow] = rows;
		if (!firstRow) {
			toast.add({
				title: 'No products available to export',
				description:
					option === 'selected'
						? 'Select at least one product to export.'
						: 'No products match this export.',
				color: 'error',
			});
			return;
		}
		const rowKeys = [...new Set(rows.flatMap((row) => Object.keys(row)))];
		const headers = [
			...stockCsvColumnOrder.filter((key) =>
				rows.some((row) => key in row),
			),
			...rowKeys.filter((key) => !stockCsvColumnKeys.has(key)),
		];
		const csv = [
			headers.map(csvCell).join(','),
			...rows.map((row) =>
				headers
					.map((key) =>
						csvCell(
							stockCsvValue(key, row[key as keyof ProductSchema]),
						),
					)
					.join(','),
			),
		].join('\r\n');
		const blob = new Blob(['\ufeff', csv], {
			type: 'text/csv;charset=utf-8',
		});
		const url = URL.createObjectURL(blob);
		const anchor = document.createElement('a');
		anchor.href = url;
		anchor.download = `stock-${formatDateInput(new Date())}.csv`;
		anchor.click();
		setTimeout(() => URL.revokeObjectURL(url), 1000);
	} catch (error) {
		if (error instanceof StockExportCancelledError) return;
		toast.add({
			title: 'Could not export stock',
			description:
				error instanceof Error &&
				error.message ===
					'Product loading stopped before all stock records were loaded.'
					? 'Product pages stopped advancing before all stock records were loaded. Check your connection and retry the export.'
					: 'Check your connection and try again.',
			color: 'error',
		});
	} finally {
		exporting.value = false;
		exportingOption.value = null;
	}
}

const {
	data: productos,
	isPending: pendingos,
	error: productsError,
	isDone: productsDone,
	isLoadingMore: loadingMoreProducts,
	loadMore: loadMoreProducts,
	suspense: sus,
} = useConvexPaginatedQuery(api.products.list, productsQueryArgs, {
	numItems: 200,
});

sus();

const parsedAllProducts = computed(() =>
	productArraySchema.safeParse(productos.value),
);
const exportsReady = computed(
	() =>
		convexAuthenticated.value &&
		!convexAuthLoading.value &&
		!pendingos.value &&
		!productsError.value &&
		parsedAllProducts.value.success,
);
const exportNotReadyTitle = computed(() => {
	if (convexAuthLoading.value || !convexAuthenticated.value) {
		return 'Waiting for sign-in';
	}
	if (pendingos.value) return 'Loading products…';
	if (productsError.value || !parsedAllProducts.value.success) {
		return 'Product data is unavailable';
	}
	return '';
});
const tableProducts = computed(() =>
	parsedAllProducts.value.success ? parsedAllProducts.value.data : [],
);
const filteredProductCount = computed(
	() => table.value?.tableApi.getFilteredRowModel().rows.length ?? 0,
);
</script>
