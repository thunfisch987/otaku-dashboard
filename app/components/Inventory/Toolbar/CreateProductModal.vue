<template>
	<UModal
		v-model:open="createProductOpen"
		title="Create Product"
		:ui="{ footer: 'justify-end' }"
		:dismissible="!isPending"
		@update:open="handleModalOpenChange"
	>
		<UButton
			id="createProductButton"
			label="Create Product"
			icon="i-lucide-package-plus"
			color="neutral"
			variant="subtle"
			:disabled="!authReady"
			:title="authReady ? undefined : authDisabledTitle"
			class="min-h-11"
		/>

		<template #body>
			<UForm
				ref="form"
				:schema="insertProductSchema"
				:state="state"
				class="space-y-4"
				@submit="createProduct"
			>
				<InventoryProductFormFields
					v-model:state="state"
					:onigiri-pricing="onigiriPricing"
					form-validation
					show-supply-cost
					:disabled="Boolean(unconfirmedMessage)"
				/>
				<UButton
					:label="
						unconfirmedMessage
							? 'Retry create product'
							: 'Create product'
					"
					color="primary"
					type="submit"
					:loading="isPending"
					:disabled="
						isPending ||
						!authReady ||
						(form?.getErrors().length ?? 0) > 0
					"
					class="min-h-11"
				/>
				<UAlert
					v-if="creationError"
					:title="alertTitle"
					:description="creationError"
					:color="unconfirmedMessage ? 'warning' : 'error'"
					:icon="
						unconfirmedMessage
							? 'i-lucide-triangle-alert'
							: 'i-lucide-circle-alert'
					"
				/>
			</UForm>
		</template>
	</UModal>
</template>

<script setup lang="ts">
import {
	insertProductSchema,
	parseProductMoney,
	type InsertProductSchema,
	type ProductSchema,
} from '../types';
import type { Table } from '@tanstack/vue-table';
import type { FormSubmitEvent } from '@nuxt/ui';
import { api } from '#convex/api';
import { describeMutationFailure } from '~/utils/mutationOutcome';
import { createRequestId } from '~/utils/requestId';

const { isLoading: convexAuthLoading, isAuthenticated: convexAuthenticated } =
	useAppConvexAuth();
const authReady = computed(
	() => convexAuthenticated.value && !convexAuthLoading.value,
);
const authDisabledTitle = computed(() =>
	convexAuthLoading.value
		? 'Waiting for sign-in'
		: 'Sign in to create products',
);
const onigiriPricingArgs = computed(() => (authReady.value ? {} : 'skip'));
const { data: onigiriPricing } = useConvexQuery(
	api.products.getOnigiriPricing,
	onigiriPricingArgs,
	{ server: false },
);

const form = useTemplateRef('form');
const table = useState<{
	tableApi: Table<ProductSchema>;
	tableRef: Ref<HTMLTableElement | null>;
} | null>('table');

const createProductOpen = useState('createProductOpen', () => false);
const state = reactive<InsertProductSchema>({
	productname: '',
	price: '',
	category: 'other',
	supplier: 'Otaku',
	amount: 0,
	picture: '',
	helperPrice: '',
	supplyCost: '',
});

const toast = useToast();
const createToken = ref(createRequestId());
const validationError = ref<string | null>(null);
const rejectedError = ref<string | null>(null);
const unconfirmedMessage = ref<string | null>(null);

function resetFormState() {
	state.productname = '';
	state.price = '';
	state.category = 'other';
	state.supplier = 'Otaku';
	state.amount = 0;
	state.picture = '';
	state.helperPrice = '';
	state.supplyCost = '';
	validationError.value = null;
	rejectedError.value = null;
	unconfirmedMessage.value = null;
	createToken.value = createRequestId();
}

function handleModalOpenChange(isOpen: boolean) {
	if (isOpen) {
		resetFormState();
		return;
	}
	if (unconfirmedMessage.value) {
		toast.add({
			title: 'Product save was unconfirmed',
			description:
				'Check Inventory for the product before creating it again.',
			color: 'warning',
		});
	}
}

const { mutate, isPending } = useConvexMutation(api.products.create);
const creationError = computed(
	() =>
		validationError.value ??
		unconfirmedMessage.value ??
		rejectedError.value ??
		null,
);
const alertTitle = computed(() => {
	if (validationError.value) return 'Check the product details';
	if (unconfirmedMessage.value)
		return 'Save unconfirmed — the product may or may not be created';
	return 'Could not create product';
});

async function createProduct(
	formSubmitEvent: FormSubmitEvent<InsertProductSchema>,
) {
	if (!authReady.value || isPending.value) return;
	validationError.value = null;
	rejectedError.value = null;
	const productname = formSubmitEvent.data.productname.trim();
	const price = parseProductMoney(formSubmitEvent.data.price);
	if (price === undefined) {
		validationError.value =
			'Enter a valid price with up to two decimal places.';
		return;
	}

	const helperPriceInput = String(
		formSubmitEvent.data.helperPrice ?? '',
	).trim();
	const helperPrice = helperPriceInput
		? parseProductMoney(helperPriceInput)
		: undefined;
	if (helperPriceInput && helperPrice === undefined) {
		validationError.value = 'Enter a valid helper price or leave it empty.';
		return;
	}
	if (helperPrice !== undefined && helperPrice > price) {
		validationError.value =
			'The helper price cannot be higher than the regular price.';
		return;
	}

	const supplyCostInput = String(
		formSubmitEvent.data.supplyCost ?? '',
	).trim();
	const supplyCost = supplyCostInput
		? parseProductMoney(supplyCostInput)
		: undefined;
	if (supplyCostInput && supplyCost === undefined) {
		validationError.value = 'Enter a valid supply cost or leave it empty.';
		return;
	}

	try {
		const result = await mutate({
			createToken: createToken.value,
			productname,
			price,
			category: formSubmitEvent.data.category,
			...(helperPrice === undefined ? {} : { helperPrice }),
			supplier: formSubmitEvent.data.supplier,
			amount: formSubmitEvent.data.amount,
			...(supplyCost === undefined ? {} : { supplyCost }),
			picture: formSubmitEvent.data.picture,
		});
		unconfirmedMessage.value = null;
		toast.add({
			title: result.duplicate
				? `${productname} was already created — no duplicate`
				: `${productname} created`,
			color: 'success',
		});
		table.value?.tableApi.toggleAllRowsSelected(false);
		createProductOpen.value = false;
	} catch (error) {
		// Keep the form open so the operator can retry safely.
		const outcome = describeMutationFailure(
			error,
			'The connection failed before the server confirmed the create. The product may or may not have been created. Retry create with the same details: if it was already created, it will not be duplicated. Check Inventory before changing details.',
		);
		if (outcome.unconfirmed) {
			unconfirmedMessage.value = outcome.message;
		} else {
			unconfirmedMessage.value = null;
			rejectedError.value = outcome.message;
		}
	}
}
</script>
