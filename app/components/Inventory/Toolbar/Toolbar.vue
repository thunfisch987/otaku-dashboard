<template>
	<div
		class="grid gap-3 rounded-xl border border-default bg-elevated/40 p-3 sm:grid-cols-2 xl:grid-cols-[minmax(16rem,1fr)_auto_auto_auto_auto_auto] xl:items-center"
	>
		<UInput
			v-model="globalFilter"
			class="w-full"
			placeholder="Search products…"
			aria-label="Search products"
			icon="i-lucide-search"
			size="lg"
		/>
		<USelect
			v-model="supplierFilter"
			:items="supplierItems"
			class="w-full sm:min-w-40"
			aria-label="Filter by supplier"
			leading-icon="i-lucide-truck"
			size="lg"
		/>
		<USelect
			v-model="categoryFilter"
			:items="categoryItems"
			class="w-full sm:min-w-40"
			aria-label="Filter by category"
			leading-icon="i-lucide-tags"
			size="lg"
		/>
		<USelect
			v-model="stockFilter"
			:items="stockItems"
			class="w-full sm:min-w-44"
			aria-label="Filter by stock status"
			leading-icon="i-lucide-boxes"
			size="lg"
		/>
		<USelect
			v-model="mobileSort"
			:items="mobileSortItems"
			class="w-full md:hidden sm:min-w-44"
			aria-label="Sort products"
			leading-icon="i-lucide-arrow-up-down"
			size="lg"
		/>
		<div class="max-md:hidden">
			<ColumnVisibilityDropdown />
		</div>
		<div class="flex flex-wrap gap-2 sm:col-span-2 xl:col-span-1">
			<DeleteProductModal />
			<CreateProductModal />
		</div>
	</div>
</template>

<script setup lang="ts">
import type { Table } from '@tanstack/vue-table';
import { productCategories, type ProductSchema } from '../types';
import DeleteProductModal from './DeleteProductModal.vue';
import CreateProductModal from './CreateProductModal.vue';
import ColumnVisibilityDropdown from './ColumnVisibilityDropdown.vue';
import type { SelectItem } from '@nuxt/ui';

const props = withDefaults(
	defineProps<{
		countsReady?: boolean;
		countsPartial?: boolean;
	}>(),
	{ countsReady: false, countsPartial: false },
);

const table = useState<{
	tableApi: Table<ProductSchema>;
	tableRef: Ref<HTMLTableElement | null>;
} | null>('table');

function countLabel(count: number) {
	return `${count}${props.countsPartial ? '+' : ''}`;
}

function withCount(label: string, count: number) {
	return props.countsReady ? `${label} (${countLabel(count)})` : label;
}

const facets = computed(() =>
	table.value?.tableApi.getColumn('supplier')?.getFacetedUniqueValues(),
);
const supplierItems = computed<SelectItem[]>(() => [
	{ label: 'All suppliers', value: 'Alle' },
	{
		label: withCount('HDJ', facets.value?.get('HDJ') ?? 0),
		value: 'HDJ',
	},
	{
		label: withCount('Otaku', facets.value?.get('Otaku') ?? 0),
		value: 'Otaku',
	},
]);
const categoryFacets = computed(() =>
	table.value?.tableApi.getColumn('category')?.getFacetedUniqueValues(),
);
const categoryItems = computed<SelectItem[]>(() => [
	{ label: 'All categories', value: 'all' },
	...productCategories.map(({ label, value }) => ({
		label: withCount(label, categoryFacets.value?.get(value) ?? 0),
		value,
	})),
]);
const stockItems: SelectItem[] = [
	{ label: 'All stock levels', value: 'all' },
	{ label: 'In stock', value: 'in' },
	{ label: 'Out of stock', value: 'out' },
];

const mobileSortItems: SelectItem[] = [
	{ label: 'Default order', value: 'default' },
	{ label: 'Name A–Z', value: 'name-asc' },
	{ label: 'Name Z–A', value: 'name-desc' },
	{ label: 'Price low–high', value: 'price-asc' },
	{ label: 'Price high–low', value: 'price-desc' },
	{ label: 'Stock low–high', value: 'stock-asc' },
	{ label: 'Stock high–low', value: 'stock-desc' },
];

const mobileSorts: Record<string, { id: string; desc: boolean } | undefined> = {
	default: undefined,
	'name-asc': { id: 'productname', desc: false },
	'name-desc': { id: 'productname', desc: true },
	'price-asc': { id: 'price', desc: false },
	'price-desc': { id: 'price', desc: true },
	'stock-asc': { id: 'amount', desc: false },
	'stock-desc': { id: 'amount', desc: true },
};

const mobileSort = ref('default');

const globalFilter = useState('globalFilter', () => '');
const supplierFilter = useState('facetedSelectValue', () => 'Alle');
const categoryFilter = useState('inventoryCategoryFilter', () => 'all');
const stockFilter = useState('inventoryStockFilter', () => 'all');

watch(
	[supplierFilter, table],
	([value]) => {
		table.value?.tableApi
			.getColumn('supplier')
			?.setFilterValue(value === 'Alle' ? undefined : value);
	},
	{ immediate: true },
);
watch(
	[categoryFilter, table],
	([value]) => {
		table.value?.tableApi
			.getColumn('category')
			?.setFilterValue(value === 'all' ? undefined : value);
	},
	{ immediate: true },
);
watch(
	[stockFilter, table],
	([value]) => {
		table.value?.tableApi
			.getColumn('amount')
			?.setFilterValue(value === 'all' ? undefined : value);
	},
	{ immediate: true },
);

watch([mobileSort, table], () => {
	const tableApi = table.value?.tableApi;
	if (!tableApi) return;
	const sort = mobileSorts[mobileSort.value];
	tableApi.setSorting(sort ? [sort] : []);
	tableApi.setPageIndex(0);
});
</script>
