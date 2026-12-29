<template>
	<UModal
		v-model:open="deleteProductOpen"
		title="Delete selected products"
		:description="deleteDescription"
		:ui="{ footer: 'justify-end' }"
	>
		<UButton
			v-if="table"
			label="Delete selected products"
			icon="i-lucide-trash-2"
			color="neutral"
			variant="subtle"
			:disabled="
				table?.tableApi?.getFilteredSelectedRowModel().rows.length < 1
			"
			:loading="isPendingMany"
			class="min-h-11"
		/>

		<template #footer>
			<div class="flex flex-wrap justify-end gap-2">
				<UButton
					color="neutral"
					label="Cancel"
					@click="deleteProductOpen = false"
				/>
				<UButton
					label="Confirm"
					color="primary"
					:loading="isPendingMany"
					:disabled="isPendingMany"
					class="min-h-11"
					@click="deleteSelected"
				/>
			</div>
			<UAlert
				v-if="errorMany"
				title="Could not delete selected products"
				:description="errorManyMessage"
				color="error"
				icon="i-lucide-circle-alert"
			/>
		</template>
	</UModal>
</template>

<script setup lang="ts">
import type { Id } from '~~/convex/_generated/dataModel';
import type { ProductSchema } from '../types';
import type { Table } from '@tanstack/vue-table';
import { api } from '#convex/api';
import { describeMutationFailure } from '~/utils/mutationOutcome';

const table = useState<{
	tableApi: Table<ProductSchema>;
	tableRef: Ref<HTMLTableElement | null>;
} | null>('table');

const deleteProductOpen = ref<boolean>(false);
const selectedProducts = computed(
	() =>
		table.value?.tableApi
			.getFilteredSelectedRowModel()
			.rows.map((row) => row.original) ?? [],
);
const deleteDescription = computed(() => {
	if (selectedProducts.value.length === 0) {
		return 'No products are selected.';
	}
	const affected = selectedProducts.value
		.map((product) => `${product.productname} (stock: ${product.amount})`)
		.join(', ');
	return `This will permanently delete ${selectedProducts.value.length} selected ${selectedProducts.value.length === 1 ? 'product' : 'products'} and its stock records: ${affected}.`;
});

const {
	mutate: mutateMany,
	isPending: isPendingMany,
	error: errorMany,
} = useConvexMutation(api.products.removeMany);
const errorManyMessage = computed(() => {
	if (!errorMany.value) return '';
	return describeMutationFailure(
		errorMany.value,
		'The connection failed before the server confirmed the delete. Check inventory before trying again.',
	).message;
});

async function deleteSelected() {
	try {
		await mutateMany({
			ids:
				table.value?.tableApi
					.getFilteredSelectedRowModel()
					.rows.map((row) => row.original._id as Id<'products'>) ??
				[],
		});
		table.value?.tableApi.toggleAllRowsSelected(false);
		deleteProductOpen.value = false;
	} catch {
		// Keep the confirmation open so the operator can retry.
	}
}
</script>
