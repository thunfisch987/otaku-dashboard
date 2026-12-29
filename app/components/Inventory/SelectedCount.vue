<template>
	<div
		class="border-t border-accented px-4 py-3.5 text-sm text-muted"
		aria-live="polite"
	>
		{{ table?.tableApi.getFilteredSelectedRowModel().rows.length ?? 0 }}
		selected of
		{{ table?.tableApi.getFilteredRowModel().rows.length ?? 0
		}}{{ countsPartial ? '+' : '' }}
		products.
		<span
			v-if="countsPartial"
			class="mt-1 block text-xs"
		>
			Counts cover products loaded so far.
		</span>
	</div>
</template>

<script setup lang="ts">
import type { ProductSchema } from './types';
import type { Table } from '@tanstack/vue-table';
import type { Ref } from 'vue';

withDefaults(
	defineProps<{
		countsPartial?: boolean;
	}>(),
	{ countsPartial: false },
);

const table = useState<{
	tableApi: Table<ProductSchema>;
	tableRef: Ref<HTMLTableElement | null>;
} | null>('table');
</script>
