<template>
	<UModal
		v-model:open="editProductOpen"
		:title="modalTitle"
		:description="modalDescription"
		:dismissible="!isPending"
		:close="!isPending"
		:ui="{ footer: 'justify-end' }"
		@update:open="onEditOpenChange"
	>
		<template #body>
			<div
				v-if="pendingStockChange"
				class="space-y-4"
			>
				<UAlert
					color="warning"
					icon="i-lucide-triangle-alert"
					title="Review the stock change"
					description="Saving replaces the recorded stock quantity for this product."
				/>
				<dl
					class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 rounded-lg border border-default bg-elevated p-4 text-sm"
				>
					<dt class="text-muted">Product</dt>
					<dd class="font-medium break-words">
						{{ pendingStockChange.productname }}
					</dd>
					<dt class="text-muted">Stock</dt>
					<dd class="font-medium tabular-nums">
						<span aria-hidden="true">
							{{ pendingStockChange.previousAmount }} →
							{{ pendingStockChange.nextAmount }} units
						</span>
						<span class="sr-only">
							from {{ pendingStockChange.previousAmount }} to
							{{ pendingStockChange.nextAmount }} units
						</span>
					</dd>
				</dl>
				<UAlert
					v-if="mutationError"
					title="Could not save product changes"
					:description="mutationError"
					color="error"
					icon="i-lucide-circle-alert"
				/>
				<div class="flex flex-wrap justify-end gap-2">
					<UButton
						label="Back to edit"
						color="neutral"
						variant="outline"
						:disabled="isPending"
						class="min-h-11"
						@click="cancelStockConfirmation"
					/>
					<UButton
						id="confirmStockChangeButton"
						label="Confirm stock change"
						color="primary"
						:loading="isPending"
						:disabled="isPending || !authReady"
						class="min-h-11"
						@click="confirmStockChange"
					/>
				</div>
			</div>
			<UForm
				v-else
				ref="form"
				:schema="patchProductSchema"
				:state="editProductState"
				class="space-y-4"
				@submit="editProduct"
			>
				<UAlert
					v-if="editFormNotice"
					role="status"
					title="Product changed"
					:description="editFormNotice"
					color="warning"
					icon="i-lucide-triangle-alert"
				/>
				<UFormField
					label="Product name"
					name="productname"
					required
				>
					<UInput
						v-model="editProductState.productname"
						placeholder="Product name"
						autocomplete="off"
						autofocus
					/>
				</UFormField>
				<UFormField
					label="Category"
					name="category"
					required
				>
					<USelect
						v-model="editProductState.category"
						:items="productCategories"
					/>
				</UFormField>
				<UFormField
					label="Price"
					name="price"
					required
					class=""
				>
					<UInput
						v-model="editProductState.price"
						inputmode="decimal"
						placeholder="0,00"
						trailing-icon="i-lucide-euro"
						:disabled="
							editProductState.category === 'onigiri' &&
							!!onigiriPricing
						"
					/>
				</UFormField>
				<UFormField
					label="Helper price"
					name="helperPrice"
					hint="Optional. Helper checkouts use the regular price when this is empty."
				>
					<UInput
						v-model="editProductState.helperPrice"
						inputmode="decimal"
						placeholder="Use regular price"
						:disabled="
							editProductState.category === 'onigiri' &&
							!!onigiriPricing
						"
					/>
				</UFormField>
				<UFormField
					label="Supply cost per item"
					name="supplyCost"
					hint="Optional. Used in preparation cost totals."
				>
					<UInput
						v-model="editProductState.supplyCost"
						inputmode="decimal"
						placeholder="0,00"
						trailing-icon="i-lucide-euro"
					/>
				</UFormField>
				<p
					v-if="editProductState.category === 'onigiri'"
					class="text-sm text-muted"
				>
					{{
						onigiriPricing
							? 'Onigiri prices are shared across all products in this category.'
							: 'These prices will initialize the shared Onigiri prices.'
					}}
				</p>
				<UFormField
					label="Supplier"
					name="supplier"
					required
				>
					<USelect
						v-model="editProductState.supplier"
						:items="items"
					/>
				</UFormField>
				<UFormField
					label="Stock quantity"
					name="amount"
					required
					:hint="stockChangeHint"
				>
					<UInputNumber
						v-model="editProductState.amount"
						placeholder="Stock quantity"
						:min="0"
					/>
				</UFormField>
				<UAlert
					v-if="mutationError"
					title="Could not save product changes"
					:description="mutationError"
					color="error"
					icon="i-lucide-circle-alert"
				/>
				<UButton
					label="Save changes"
					color="primary"
					type="submit"
					:loading="isPending"
					:disabled="
						isPending ||
						!authReady ||
						form?.getErrors().length !== 0
					"
					class="min-h-11"
				/>
			</UForm>
		</template>
	</UModal>
</template>

<script setup lang="ts">
import { rebaseEditFormOnLiveProduct, resetFormState } from './forms';
import {
	parseProductMoney,
	patchProductSchema,
	productCategories,
	type PatchProductSchema,
	type ProductSchema,
} from './types';
import type { FormSubmitEvent } from '@nuxt/ui';
import type { Table } from '@tanstack/vue-table';
import type { Ref } from 'vue';
import { api } from '#convex/api';
import type { Id } from '~~/convex/_generated/dataModel';
import { formatMoneyInput } from '~/utils/currency';

const { isLoading: convexAuthLoading, isAuthenticated: convexAuthenticated } =
	useAppConvexAuth();
const authReady = computed(
	() => convexAuthenticated.value && !convexAuthLoading.value,
);
const onigiriPricingArgs = computed(() => (authReady.value ? {} : 'skip'));
const { data: onigiriPricing } = useConvexQuery(
	api.products.getOnigiriPricing,
	onigiriPricingArgs,
	{ server: false },
);

const table = useState<{
	tableApi: Table<ProductSchema>;
	tableRef: Ref<HTMLTableElement | null>;
} | null>('table');

const form = useTemplateRef('form');
const items: {
	label: ProductSchema['supplier'];
	value: ProductSchema['supplier'];
}[] = [
	{ label: 'HDJ', value: 'HDJ' },
	{ label: 'Otaku', value: 'Otaku' },
];

const DEFAULT_STATE = {
	productname: '',
	price: '',
	supplier: 'Otaku',
	amount: 0,
	picture: '',
	_id: '',
	category: 'other',
	updatedAt: 0,
} as const;
const editProductOpen = useState('editProductOpen', () => false);
const editProductOriginalAmount = useState<number>(
	'editProductOriginalAmount',
	() => 0,
);
const editProductState = useState<PatchProductSchema>(
	'editProductState',
	() => DEFAULT_STATE,
);

type ProductUpdateArgs = {
	id: Id<'products'>;
	expectedUpdatedAt: number;
	productname: string;
	supplier: PatchProductSchema['supplier'];
	price: number;
	category: PatchProductSchema['category'];
	helperPrice: number | null;
	picture: PatchProductSchema['picture'];
	supplyCost: number | null;
	amount?: number;
	expectedAmount?: number;
};

type PendingStockChange = {
	productname: string;
	previousAmount: number;
	nextAmount: number;
	args: ProductUpdateArgs;
};

const pendingStockChange = ref<PendingStockChange | null>(null);
const editFormNotice = ref<string | null>(null);
const modalTitle = computed(() =>
	pendingStockChange.value ? 'Confirm stock change' : 'Edit product',
);
const modalDescription = computed(() =>
	pendingStockChange.value
		? 'Review the product and stock quantity before saving.'
		: 'Update product details and stock quantity.',
);
const stockChangeHint = computed(() =>
	editProductState.value.amount !== editProductOriginalAmount.value
		? 'You will confirm this stock change before saving.'
		: undefined,
);

watch(
	() =>
		[
			editProductState.value.category,
			onigiriPricing.value?.price,
			onigiriPricing.value?.helperPrice,
		] as const,
	([category, sharedPrice, sharedHelperPrice]) => {
		if (category !== 'onigiri' || sharedPrice === undefined) return;
		editProductState.value.price = formatMoneyInput(sharedPrice);
		editProductState.value.helperPrice =
			sharedHelperPrice === undefined
				? ''
				: formatMoneyInput(sharedHelperPrice);
	},
);

const toast = useToast();
const { mutate, isPending, error } = useConvexMutation(api.products.update);

function describeMutationError(error: unknown): string | undefined {
	if (!(error instanceof Error)) return undefined;
	// Convex wraps server errors in request metadata and stack noise; show
	// the operator-facing reason like the POS checkout error helper does.
	const match =
		/Uncaught Error: ([^\n]+)|\[CONVEX M\([^)]*\)\]\s*([^\n]+)/.exec(
			error.message,
		);
	return match ? (match[1] ?? match[2]) : error.message;
}

const mutationError = computed(() => describeMutationError(error.value));

watch(editProductOpen, (isOpen) => {
	pendingStockChange.value = null;
	editFormNotice.value = null;
	if (!isOpen) return;
	error.value = null;
});

watch(pendingStockChange, async (pending) => {
	if (!pending) return;
	await nextTick();
	document.getElementById('confirmStockChangeButton')?.focus();
});

function onEditOpenChange(isOpen: boolean) {
	if (!isOpen) return;
	resetFormState();
}

function cancelStockConfirmation() {
	if (isPending.value) return;
	const liveProduct = table.value?.tableApi
		.getCoreRowModel()
		.rows.find(
			(row) => String(row.original._id) === editProductState.value._id,
		)?.original;
	if (liveProduct && rebaseEditFormOnLiveProduct(liveProduct)) {
		// The product moved while the confirmation was open; the form was
		// refreshed so the next save uses the current updatedAt and stock
		// instead of repeating the stale-edit conflict. Tell the operator
		// that their unsaved entries were replaced.
		editFormNotice.value =
			'The product changed while you were editing. The form was refreshed with the latest saved values.';
	}
	error.value = null;
	pendingStockChange.value = null;
}

async function saveProduct(args: ProductUpdateArgs) {
	error.value = null;
	try {
		await toast.promise(mutate(args), {
			loading: { title: 'Saving product…' },
			success: { title: 'Product updated', color: 'success' },
		});
		table.value?.tableApi.toggleAllRowsSelected(false);
		pendingStockChange.value = null;
		editProductOpen.value = false;
	} catch {
		// Keep the form or confirmation open so the operator can review the
		// entered stock value and retry. The mutation error is shown inline;
		// the loading toast closes itself because no error state is passed to
		// toast.promise.
	}
}

async function editProduct(
	formSubmitEvent: FormSubmitEvent<PatchProductSchema>,
) {
	if (isPending.value || !authReady.value) return;
	// The form schema already rejects malformed money strings; parsing here
	// turns the accepted comma (or period) decimal into a number.
	const data = formSubmitEvent.data;
	const price = parseProductMoney(data.price);
	if (price === undefined) return;
	const originalAmount = editProductOriginalAmount.value;
	const stockChanged = data.amount !== originalAmount;
	const productname = data.productname.trim();
	const args: ProductUpdateArgs = {
		id: data._id as Id<'products'>,
		expectedUpdatedAt: data.updatedAt,
		productname,
		supplier: data.supplier,
		price,
		category: data.category,
		helperPrice: parseProductMoney(data.helperPrice) ?? null,
		picture: data.picture,
		supplyCost: parseProductMoney(data.supplyCost) ?? null,
		...(stockChanged
			? { amount: data.amount, expectedAmount: originalAmount }
			: {}),
	};
	if (stockChanged) {
		pendingStockChange.value = {
			productname,
			previousAmount: originalAmount,
			nextAmount: data.amount,
			args,
		};
		return;
	}
	await saveProduct(args);
}

async function confirmStockChange() {
	const pending = pendingStockChange.value;
	if (!pending || isPending.value || !authReady.value) return;
	await saveProduct(pending.args);
}
</script>
