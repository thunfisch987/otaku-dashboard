<template>
	<div class="flex flex-wrap items-center justify-center gap-3 pt-4">
		<span class="text-sm font-medium text-muted">Rows per page</span>
		<UInputNumber
			v-model="pagination.pageSize"
			aria-label="Rows per page"
			:min="5"
			:max="200"
			:step="5"
			class="w-36"
			:ui="{
				base: 'min-h-11 ps-12 pe-12',
				increment: 'pe-0',
				decrement: 'ps-0',
			}"
			:increment="{ class: 'min-h-11 min-w-11 justify-center' }"
			:decrement="{ class: 'min-h-11 min-w-11 justify-center' }"
			@update:model-value="(value) => table?.tableApi.setPageSize(value)"
		/>
		<UPagination
			:default-page="
				(table?.tableApi.getState().pagination.pageIndex || 0) + 1
			"
			:items-per-page="table?.tableApi.getState().pagination.pageSize"
			:total="table?.tableApi.getFilteredRowModel().rows.length"
			class="[&_button]:min-h-11 [&_button]:min-w-11"
			@update:page="(p) => table?.tableApi.setPageIndex(p - 1)"
		/>
	</div>
</template>

<script setup lang="ts">
import type { ProductSchema } from './types';
import type { Table } from '@tanstack/vue-table';

const pagination = useState<{ pageIndex: number; pageSize: number }>(
	'pagination',
);

const table = useState<{
	tableApi: Table<ProductSchema>;
	tableRef: Ref<HTMLTableElement | null>;
} | null>('table');
</script>
