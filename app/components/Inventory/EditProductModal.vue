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
				v-if="pendingChange"
				class="space-y-4"
			>
				<UAlert
					v-if="pendingChange.stock"
					color="warning"
					icon="i-lucide-triangle-alert"
					title="Review the stock change"
					description="Saving replaces the recorded stock quantity for this product."
				/>
				<UAlert
					v-if="pendingChange.category"
					color="warning"
					icon="i-lucide-triangle-alert"
					title="Review the category change"
					:description="pendingCategoryDescription"
				/>
				<dl
					class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 rounded-lg border border-default bg-elevated p-4 text-sm"
				>
					<dt class="text-muted">Product</dt>
					<dd class="font-medium break-words">
						{{ pendingChange.productname }}
					</dd>
					<template v-if="pendingChange.stock">
						<dt class="text-muted">Stock</dt>
						<dd class="font-medium tabular-nums">
							<span aria-hidden="true">
								{{ pendingChange.stock.previousAmount }} →
								{{ pendingChange.stock.nextAmount }} units
							</span>
							<span class="sr-only">
								from {{ pendingChange.stock.previousAmount }} to
								{{ pendingChange.stock.nextAmount }} units
							</span>
						</dd>
					</template>
					<template v-if="pendingChange.category">
						<dt class="text-muted">Category</dt>
						<dd class="font-medium">
							<span aria-hidden="true">
								{{
									categoryLabel(
										pendingChange.category.previousCategory,
									)
								}}
								→
								{{
									categoryLabel(
										pendingChange.category.nextCategory,
									)
								}}
							</span>
							<span class="sr-only">
								from
								{{
									categoryLabel(
										pendingChange.category.previousCategory,
									)
								}}
								to
								{{
									categoryLabel(
										pendingChange.category.nextCategory,
									)
								}}
							</span>
						</dd>
					</template>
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
						@click="cancelConfirmation"
					/>
					<UButton
						id="confirmProductChangeButton"
						:label="confirmLabel"
						color="primary"
						:loading="isPending"
						:disabled="isPending || !authReady"
						class="min-h-11"
						@click="confirmChange"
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
				<p
					v-if="checkingPreorderUsage"
					class="text-sm text-muted"
				>
					Checking whether this product is used on preorder forms…
				</p>
				<UAlert
					v-else-if="categoryChangeWarning"
					color="warning"
					icon="i-lucide-triangle-alert"
					title="This product is used on preorder forms"
					:description="categoryChangeWarning"
				/>
				<p
					v-else-if="categoryChanged && preorderUsageError"
					class="text-sm text-warning"
				>
					Could not check whether this product is used on preorder
					forms. Try again before changing its category.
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
						checkingPreorderUsage ||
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

function categoryLabel(category: PatchProductSchema['category']) {
	return (
		productCategories.find((entry) => entry.value === category)?.label ??
		category
	);
}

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
const editProductOriginalCategory = useState<PatchProductSchema['category']>(
	'editProductOriginalCategory',
	() => 'other',
);
const editProductState = useState<PatchProductSchema>(
	'editProductState',
	() => DEFAULT_STATE,
);

const categoryChanged = computed(
	() => editProductState.value.category !== editProductOriginalCategory.value,
);
const preorderUsageArgs = computed(() => {
	if (
		convexAuthLoading.value ||
		!convexAuthenticated.value ||
		!editProductOpen.value ||
		!categoryChanged.value ||
		!editProductState.value._id
	) {
		return 'skip';
	}
	return { productId: editProductState.value._id as Id<'products'> };
});
const {
	data: preorderUsage,
	isPending: preorderUsagePending,
	error: preorderUsageError,
} = useConvexQuery(api.products.getPreorderFormUsage, preorderUsageArgs, {
	server: false,
});
const checkingPreorderUsage = computed(
	() =>
		categoryChanged.value &&
		preorderUsageArgs.value !== 'skip' &&
		preorderUsagePending.value,
);

function formatUsageNames(usage: {
	names: string[];
	truncated: boolean;
}): string {
	const names = usage.truncated ? [...usage.names, 'and more'] : usage.names;
	return names.length > 0 ? ` (${names.join(', ')})` : '';
}

const categoryChangeWarning = computed(() => {
	if (!categoryChanged.value || !preorderUsage.value?.used) return null;
	const formList = formatUsageNames(preorderUsage.value);
	return (
		`Used on preorder forms${formList}. Existing forms keep this ` +
		'product in its current section while pricing follows the ' +
		`${categoryLabel(editProductState.value.category)} category. ` +
		'You will confirm before saving.'
	);
});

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
	confirmCategoryChange?: boolean;
};

type StockChange = {
	previousAmount: number;
	nextAmount: number;
};

type CategoryChangeConfirmation = {
	previousCategory: PatchProductSchema['category'];
	nextCategory: PatchProductSchema['category'];
	names: string[];
	truncated: boolean;
};

type PendingProductChange = {
	productname: string;
	stock?: StockChange;
	category?: CategoryChangeConfirmation;
	args: ProductUpdateArgs;
};

const pendingChange = ref<PendingProductChange | null>(null);
const editFormNotice = ref<string | null>(null);
const modalTitle = computed(() => {
	const pending = pendingChange.value;
	if (!pending) return 'Edit product';
	if (pending.stock && pending.category) return 'Confirm product changes';
	return pending.category
		? 'Confirm category change'
		: 'Confirm stock change';
});
const modalDescription = computed(() =>
	pendingChange.value
		? 'Review the changes before saving.'
		: 'Update product details and stock quantity.',
);
const pendingCategoryDescription = computed(() => {
	const change = pendingChange.value?.category;
	if (!change) return '';
	const from = categoryLabel(change.previousCategory);
	const to = categoryLabel(change.nextCategory);
	const formList = formatUsageNames(change);
	return (
		`This product is on preorder forms${formList}. Changing its category ` +
		`from ${from} to ${to} leaves it in its existing section on those ` +
		'forms while pricing follows the new category.'
	);
});
const confirmLabel = computed(() => {
	const pending = pendingChange.value;
	if (!pending) return 'Confirm changes';
	if (pending.stock && pending.category) {
		return 'Confirm stock and category changes';
	}
	if (pending.category) return 'Confirm category change';
	return 'Confirm stock change';
});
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

const localError = ref<string | null>(null);
const mutationError = computed(
	() => localError.value ?? describeMutationError(error.value),
);

watch(editProductOpen, (isOpen) => {
	pendingChange.value = null;
	editFormNotice.value = null;
	if (!isOpen) return;
	error.value = null;
	localError.value = null;
});

watch(
	() => editProductState.value.category,
	() => {
		localError.value = null;
	},
);

watch(pendingChange, async (pending) => {
	if (!pending) return;
	await nextTick();
	document.getElementById('confirmProductChangeButton')?.focus();
});

function onEditOpenChange(isOpen: boolean) {
	if (!isOpen) return;
	resetFormState();
}

function cancelConfirmation() {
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
	localError.value = null;
	pendingChange.value = null;
}

async function saveProduct(args: ProductUpdateArgs) {
	error.value = null;
	localError.value = null;
	try {
		await toast.promise(mutate(args), {
			loading: { title: 'Saving product…' },
			success: { title: 'Product updated', color: 'success' },
		});
		table.value?.tableApi.toggleAllRowsSelected(false);
		pendingChange.value = null;
		editProductOpen.value = false;
	} catch {
		// Keep the form or confirmation open so the operator can review the
		// entered values and retry. The mutation error is shown inline; the
		// loading toast closes itself because no error state is passed to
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
	const originalCategory = editProductOriginalCategory.value;
	const categoryChangedOnSubmit = data.category !== originalCategory;
	const productname = data.productname.trim();
	localError.value = null;
	if (checkingPreorderUsage.value) return;
	if (categoryChangedOnSubmit && preorderUsageError.value) {
		localError.value =
			'Could not check whether this product is used on preorder forms. ' +
			'Try again before changing its category.';
		return;
	}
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
	};
	let categoryConfirmation: CategoryChangeConfirmation | undefined;
	if (categoryChangedOnSubmit) {
		const usage = preorderUsage.value;
		if (!usage) {
			localError.value =
				'Could not check whether this product is used on preorder ' +
				'forms. Try again before changing its category.';
			return;
		}
		if (usage.used) {
			categoryConfirmation = {
				previousCategory: originalCategory,
				nextCategory: data.category,
				names: usage.names,
				truncated: usage.truncated,
			};
		}
	}
	if (stockChanged || categoryConfirmation) {
		pendingChange.value = {
			productname,
			stock: stockChanged
				? { previousAmount: originalAmount, nextAmount: data.amount }
				: undefined,
			category: categoryConfirmation,
			args: {
				...args,
				...(categoryConfirmation
					? { confirmCategoryChange: true }
					: {}),
				...(stockChanged
					? { amount: data.amount, expectedAmount: originalAmount }
					: {}),
			},
		};
		return;
	}
	await saveProduct(args);
}

async function confirmChange() {
	const pending = pendingChange.value;
	if (!pending || isPending.value || !authReady.value) return;
	await saveProduct(pending.args);
}
</script>
