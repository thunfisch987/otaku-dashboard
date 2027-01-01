<template>
	<div class="mx-auto w-full max-w-7xl space-y-6 px-4 py-6 sm:px-6 lg:px-8">
		<header>
			<h1 class="text-3xl font-semibold">Preorder forms</h1>
		</header>

		<UAlert
			v-if="pageError"
			:title="pageError.title"
			:description="pageError.message"
			color="error"
			icon="i-lucide-circle-alert"
		/>
		<UAlert
			v-if="formSaveUnconfirmed"
			title="Save unconfirmed — the form may or may not have been created"
			:description="`${formSaveUnconfirmed} Retry save with the same details: if it was already created, it will not be duplicated. Check the created forms list before changing details.`"
			color="warning"
			icon="i-lucide-triangle-alert"
		/>
		<UAlert
			v-if="!convexAuthLoading && !convexAuthenticated"
			title="You are not connected to inventory products"
			description="Sign in again to load inventory items available for this form."
			color="error"
			icon="i-lucide-circle-alert"
		/>
		<div
			v-if="productsError"
			class="space-y-2"
		>
			<UAlert
				title="Inventory products could not be loaded"
				description="Retry to load the inventory items available for this form."
				color="error"
				icon="i-lucide-circle-alert"
			/>
			<UButton
				variant="outline"
				icon="i-lucide-refresh-cw"
				:disabled="productsPending"
				@click="resetProductsQuery"
				>Retry inventory loading</UButton
			>
		</div>

		<UCard>
			<template #header
				><h2 class="text-xl font-semibold">
					Create a preorder form
				</h2></template
			>
			<UForm
				:state="formState"
				class="space-y-5"
				@submit="saveForm"
			>
				<div class="grid gap-4 md:grid-cols-3">
					<UFormField
						label="Form name"
						name="name"
						required
					>
						<UInput
							v-model="formState.name"
							class="w-full"
							maxlength="120"
							placeholder="Spring event preorder"
							size="lg"
							:disabled="Boolean(formSaveUnconfirmed)"
						/>
					</UFormField>
					<UFormField
						label="Event date"
						name="eventDate"
						required
					>
						<DatePicker
							v-model:calendar-model="eventDate"
							:disabled="Boolean(formSaveUnconfirmed)"
						/>
					</UFormField>
					<UFormField label="Close date and time (optional)">
						<div class="flex flex-wrap gap-2">
							<DatePicker
								v-model:calendar-model="closeDate"
								:disabled="Boolean(formSaveUnconfirmed)"
							/>
							<UInput
								v-model="formState.closeTime"
								aria-label="Close time"
								type="time"
								size="lg"
								:disabled="Boolean(formSaveUnconfirmed)"
							/>
						</div>
					</UFormField>
				</div>

				<div class="flex flex-wrap gap-x-8 gap-y-3">
					<UCheckbox
						v-model="formState.includeFood"
						label="Include food step"
						:disabled="Boolean(formSaveUnconfirmed)"
					/>
					<UCheckbox
						v-model="formState.includeSnacks"
						label="Include snacks step"
						:disabled="Boolean(formSaveUnconfirmed)"
					/>
					<UCheckbox
						v-model="formState.isActive"
						label="Activate after creating"
						:disabled="Boolean(formSaveUnconfirmed)"
					/>
				</div>

				<UCard variant="subtle">
					<div class="space-y-5">
						<section
							v-for="section in sections"
							v-show="
								section.key === 'onigiri' || section.enabled
							"
							:key="section.key"
							class="space-y-2"
						>
							<div>
								<h3 class="font-semibold">
									{{ section.label }}
								</h3>
								<p
									v-if="section.key === 'onigiri'"
									class="text-sm text-muted"
								>
									Onigiri is always included. Add at least one
									product categorized as Onigiri.
								</p>
								<p
									v-else
									class="text-sm text-muted"
								>
									Only products categorized as
									{{ section.label }} appear here.
								</p>
							</div>
							<div
								v-if="itemsFor(section.key).length"
								class="flex flex-wrap gap-2"
							>
								<UBadge
									v-for="item in itemsFor(section.key)"
									:key="item.productId"
									color="primary"
									variant="subtle"
									class="gap-2 py-1.5"
								>
									{{ item.productname }}
									<template v-if="item.price !== undefined">
										·
										{{ formatCurrency(item.price) }}
									</template>
									<UButton
										size="xs"
										color="neutral"
										variant="ghost"
										icon="i-lucide-x"
										class="min-h-11 min-w-11 justify-center"
										:aria-label="
											'Remove ' + item.productname
										"
										:disabled="Boolean(formSaveUnconfirmed)"
										@click="removeItem(item.productId)"
									/>
								</UBadge>
							</div>
							<div class="flex flex-col gap-2 sm:flex-row">
								<USelectMenu
									v-model="selectedProduct[section.key]"
									:items="productsFor(section.key)"
									:loading="productsPending"
									:disabled="
										!convexAuthenticated ||
										Boolean(formSaveUnconfirmed)
									"
									label-key="productname"
									value-key="_id"
									placeholder="Choose an inventory product"
									class="w-full min-w-0 sm:min-w-64 sm:flex-1"
									size="lg"
								/>
								<UButton
									class="min-h-11"
									icon="i-lucide-plus"
									:disabled="
										!convexAuthenticated ||
										!selectedProduct[section.key] ||
										Boolean(formSaveUnconfirmed)
									"
									@click="addItem(section.key)"
									>Add
									{{ section.label.toLowerCase() }}
									item</UButton
								>
							</div>
						</section>
					</div>
					<div
						v-if="
							convexAuthenticated &&
							!productsDone &&
							!productsPending &&
							!productsError
						"
						class="flex justify-center"
					>
						<UButton
							variant="outline"
							icon="i-lucide-chevrons-down"
							:loading="productsLoadingMore"
							:disabled="productsLoadingMore"
							@click="() => loadMoreProducts()"
							>Load more inventory products</UButton
						>
					</div>
				</UCard>

				<UCollapsible
					v-model:open="createProductOpen"
					:unmount-on-hide="false"
					class="rounded-lg border border-dashed border-default bg-elevated/50"
				>
					<button
						type="button"
						class="flex w-full items-center justify-between gap-4 p-4 text-left sm:px-6"
						:disabled="Boolean(formSaveUnconfirmed)"
					>
						<span class="min-w-0">
							<span class="block font-semibold">
								Create an inventory product
							</span>
							<span class="mt-1 block text-sm text-muted">
								{{ createProductSummary }}
							</span>
							<span
								v-if="!createProductOpen && newProductHasInput"
								class="mt-1 block text-sm text-warning"
							>
								Product details entered — expand to review or
								create it.
							</span>
						</span>
						<UIcon
							name="i-lucide-chevron-down"
							class="size-5 shrink-0 text-muted transition-transform duration-200"
							:class="{ 'rotate-180': createProductOpen }"
						/>
					</button>
					<template #content>
						<div class="border-t border-default p-4 sm:p-6">
							<InventoryProductFormFields
								v-model:state="newProduct"
								:onigiri-pricing="onigiriPricing"
								compact
								show-supply-cost
								:disabled="
									Boolean(newProductUnconfirmed) ||
									Boolean(formSaveUnconfirmed)
								"
							/>
							<UAlert
								v-if="newProductUnconfirmed"
								class="mt-3"
								title="Save unconfirmed — the product may or may not have been created"
								:description="`${newProductUnconfirmed} Retry create with the same details: if it was already created, it will not be duplicated. Check inventory before changing details.`"
								color="warning"
								icon="i-lucide-triangle-alert"
							/>
							<div class="mt-3 flex flex-wrap items-end gap-3">
								<UButton
									class="min-h-11"
									icon="i-lucide-package-plus"
									:loading="createProductPending"
									:disabled="
										!newProduct.productname.trim() ||
										createProductPending ||
										Boolean(formSaveUnconfirmed)
									"
									@click="createInventoryProduct"
									>{{
										newProductUnconfirmed
											? 'Retry create product'
											: 'Create product'
									}}</UButton
								>
							</div>
						</div>
					</template>
				</UCollapsible>

				<div class="flex flex-wrap gap-3">
					<UButton
						type="submit"
						icon="i-lucide-save"
						size="lg"
						:loading="savePending"
						:disabled="!canSave || savePending"
						>{{
							formSaveUnconfirmed
								? 'Retry save form'
								: 'Save form'
						}}</UButton
					>
					<UButton
						color="neutral"
						variant="outline"
						icon="i-lucide-rotate-ccw"
						size="lg"
						:disabled="Boolean(formSaveUnconfirmed)"
						@click="resetForm"
						>Reset</UButton
					>
				</div>
			</UForm>
		</UCard>

		<UCard>
			<template #header
				><h2 class="text-xl font-semibold">Created forms</h2></template
			>
			<div
				v-if="formsPending"
				class="py-4 text-center text-muted"
			>
				Loading forms…
			</div>
			<UAlert
				v-else-if="!convexAuthenticated"
				title="You are not connected to preorder forms"
				description="Sign in again to load created forms."
				color="error"
				icon="i-lucide-circle-alert"
			/>
			<div
				v-else-if="formsError"
				class="space-y-2"
			>
				<UAlert
					title="Forms could not be loaded"
					description="Retry to load created forms."
					color="error"
					icon="i-lucide-circle-alert"
				/>
				<UButton
					variant="outline"
					icon="i-lucide-refresh-cw"
					:disabled="formsPending"
					@click="resetFormsQuery"
					>Retry forms</UButton
				>
			</div>
			<p
				v-else-if="!forms?.length"
				class="py-4 text-muted"
			>
				No preorder forms have been created yet.
			</p>
			<div
				v-else
				class="grid gap-4 md:grid-cols-2 xl:grid-cols-3"
			>
				<UCard
					v-for="form in forms"
					:key="form._id"
				>
					<div>
						<h3 class="text-lg font-semibold">
							{{ form.name }}
						</h3>
						<UBadge
							:color="
								formStatus(form) === 'Open'
									? 'success'
									: formStatus(form) === 'Closed'
										? 'warning'
										: 'neutral'
							"
							variant="subtle"
							class="mt-1"
						>
							{{ formStatus(form) }}
						</UBadge>
						<p class="text-sm text-muted">
							Event: {{ formatDate(form.eventDate) }}
						</p>
						<p class="text-sm text-muted">
							{{
								form.closeAt === null
									? 'No closing time'
									: 'Closes ' + formatDateTime(form.closeAt)
							}}
						</p>
					</div>
					<div class="mt-3 flex flex-wrap gap-2">
						<UBadge
							color="primary"
							variant="subtle"
							>Onigiri</UBadge
						>
						<UBadge
							v-if="form.includeFood"
							color="warning"
							variant="subtle"
							>Food</UBadge
						>
						<UBadge
							v-if="form.includeSnacks"
							color="success"
							variant="subtle"
							>Snacks</UBadge
						>
					</div>
					<div class="mt-4 flex flex-wrap gap-2">
						<UButton
							class="min-h-11"
							variant="soft"
							icon="i-lucide-copy"
							@click="copyFormLink(form.slug, formStatus(form))"
							>Copy public link</UButton
						>
						<UButton
							class="min-h-11"
							color="neutral"
							variant="outline"
							icon="i-lucide-clipboard-list"
							@click="selectForm(form._id)"
							>View preparation</UButton
						>
						<UButton
							v-if="form.isActive"
							class="min-h-11"
							color="error"
							variant="outline"
							icon="i-lucide-power-off"
							:loading="pendingActivationId === form._id"
							:disabled="
								pendingActivationId !== null &&
								pendingActivationId !== form._id
							"
							:aria-label="`Disable form: ${form.name}`"
							@click="toggleForm(form._id, false)"
							>Disable form</UButton
						>
						<UButton
							v-else
							class="min-h-11"
							color="success"
							variant="soft"
							icon="i-lucide-power"
							:loading="pendingActivationId === form._id"
							:disabled="
								pendingActivationId !== null &&
								pendingActivationId !== form._id
							"
							:aria-label="`Enable form: ${form.name}`"
							@click="toggleForm(form._id, true)"
							>Enable form</UButton
						>
					</div>
				</UCard>
			</div>
			<div
				v-if="
					convexAuthenticated &&
					!formsDone &&
					!formsPending &&
					!formsError
				"
				class="mt-4 flex justify-center"
			>
				<UButton
					variant="outline"
					icon="i-lucide-chevrons-down"
					:loading="formsLoadingMore"
					:disabled="formsLoadingMore"
					@click="() => loadMoreForms()"
					>Load older forms</UButton
				>
			</div>
		</UCard>

		<PreorderReview
			v-if="selectedFormId"
			:form-id="selectedFormId"
			:form-name="selectedForm?.name"
			@close="selectedFormId = null"
		/>
	</div>
</template>

<script setup lang="ts">
import { api } from '#convex/api';
import PreorderReview from '~/components/Preorder/Review.vue';
import { formatCurrency, formatMoneyInput } from '~/utils/currency';
import { describeMutationFailure } from '~/utils/mutationOutcome';
import { createRequestId } from '~/utils/requestId';
import type { Id } from '~~/convex/_generated/dataModel';
import { CalendarDateTime, type CalendarDate } from '@internationalized/date';
import {
	parseProductMoney,
	productCategories,
	type ProductCreationFormState,
	type ProductCategory,
} from '~/components/Inventory/types';

type Section = 'food' | 'snacks' | 'onigiri';
type FormProduct = {
	_id: Id<'products'>;
	productname: string;
	price: number;
	amount: number;
	category: ProductCategory;
};

const formState = reactive({
	name: '',
	closeTime: '18:00',
	includeFood: false,
	includeSnacks: false,
	isActive: false,
	items: [] as { productId: Id<'products'>; section: Section }[],
});
const eventDate = shallowRef<CalendarDate>();
const closeDate = shallowRef<CalendarDate>();
const sections = computed(() => [
	{ key: 'onigiri' as const, label: 'Onigiri', enabled: true },
	{ key: 'food' as const, label: 'Food', enabled: formState.includeFood },
	{
		key: 'snacks' as const,
		label: 'Snacks',
		enabled: formState.includeSnacks,
	},
]);
watch(
	() => formState.includeFood,
	(enabled) => {
		if (!enabled)
			formState.items = formState.items.filter(
				(item) => item.section !== 'food',
			);
	},
);
watch(
	() => formState.includeSnacks,
	(enabled) => {
		if (!enabled)
			formState.items = formState.items.filter(
				(item) => item.section !== 'snacks',
			);
	},
);

const selectedProduct = reactive<Record<Section, Id<'products'> | undefined>>({
	onigiri: undefined,
	food: undefined,
	snacks: undefined,
});
const newProduct = reactive<ProductCreationFormState>({
	productname: '',
	price: '',
	helperPrice: '',
	supplyCost: '',
	category: 'onigiri' as ProductCategory,
	supplier: 'Otaku' as 'HDJ' | 'Otaku',
	amount: 0,
});
// Collapsed by default so the optional create-product form does not push the
// section pickers down; the header still states where a new product lands.
const createProductOpen = ref(false);
const createProductSummary = computed(() => {
	if (newProduct.category === 'other') {
		return 'Creates an inventory product only; it is not added to this form.';
	}
	const label =
		productCategories.find((entry) => entry.value === newProduct.category)
			?.label ?? 'selected';
	return `Creates an inventory product and adds it to the ${label} section of this form.`;
});
const newProductHasInput = computed(() => {
	if (
		newProduct.productname.trim().length > 0 ||
		(newProduct.supplyCost ?? '').trim().length > 0 ||
		newProduct.amount > 0
	) {
		return true;
	}
	// Shared Onigiri prices prefill the price fields, so only a value that
	// differs from that prefill counts as an entry by the operator.
	const shared =
		newProduct.category === 'onigiri' ? onigiriPricing.value : null;
	const typed = (value: string | undefined, prefill: string) => {
		const input = String(value ?? '').trim();
		return input.length > 0 && input !== prefill;
	};
	return (
		typed(newProduct.price, shared ? formatMoneyInput(shared.price) : '') ||
		typed(
			newProduct.helperPrice,
			shared?.helperPrice === undefined
				? ''
				: formatMoneyInput(shared.helperPrice),
		)
	);
});
const pageError = ref<{ title: string; message: string } | null>(null);
const formCreateToken = ref(createRequestId());
const formAttemptSignature = ref<string | null>(null);
const formSaveUnconfirmed = ref<string | null>(null);
const newProductCreateToken = ref(createRequestId());
const newProductUnconfirmed = ref<string | null>(null);
const toast = useToast();
const runtimeConfig = useRuntimeConfig();

const { isLoading: convexAuthLoading, isAuthenticated: convexAuthenticated } =
	useAppConvexAuth();
const productsQueryArgs = computed(() =>
	convexAuthLoading.value || !convexAuthenticated.value ? 'skip' : {},
);
const formsQueryArgs = computed(() =>
	convexAuthLoading.value || !convexAuthenticated.value ? 'skip' : {},
);
const {
	data: products,
	isPending: productsQueryPending,
	isDone: productsDone,
	isLoadingMore: productsLoadingMore,
	loadMore: loadMoreProducts,
	error: productsError,
	reset: resetProductsQuery,
} = useConvexPaginatedQuery(api.products.list, productsQueryArgs, {
	numItems: 200,
});
const { data: onigiriPricing } = useConvexQuery(
	api.products.getOnigiriPricing,
	productsQueryArgs,
	{ server: false },
);
const productsPending = computed(
	() => convexAuthLoading.value || productsQueryPending.value,
);
const availableProducts = computed(
	() => (products.value ?? []) as FormProduct[],
);
const selectedProductIds = computed(
	() => new Set(formState.items.map((item) => item.productId)),
);
const productById = computed(
	() =>
		new Map(
			availableProducts.value.map((product) => [product._id, product]),
		),
);
function productsFor(section: Section) {
	return availableProducts.value.filter(
		(product) =>
			product.category === section &&
			!selectedProductIds.value.has(product._id),
	);
}
function itemsFor(section: Section) {
	return formState.items
		.filter((item) => item.section === section)
		.map((item) => {
			const product = productById.value.get(item.productId);
			return {
				...item,
				productname:
					product?.productname ?? 'Product no longer available',
				price: product?.price,
			};
		});
}
function addItem(section: Section) {
	const productId = selectedProduct[section];
	if (
		!productId ||
		formState.items.some((item) => item.productId === productId)
	)
		return;
	formState.items.push({ productId, section });
	selectedProduct[section] = undefined;
}
function removeItem(productId: Id<'products'>) {
	formState.items = formState.items.filter(
		(item) => item.productId !== productId,
	);
}

const canSave = computed(
	() =>
		formState.name.trim().length > 0 &&
		!!eventDate.value &&
		formState.items.some((item) => item.section === 'onigiri'),
);
const { mutate: createForm, isPending: savePending } = useConvexMutation(
	api.preorders.createForm,
);
function calendarDateToTimestamp(date: CalendarDate) {
	return new CalendarDateTime(
		date.calendar,
		date.era,
		date.year,
		date.month,
		date.day,
	)
		.toDate('Europe/Berlin')
		.getTime();
}
function calendarDateTimeToTimestamp(
	date: CalendarDate,
	hours: number,
	minutes: number,
) {
	return new CalendarDateTime(
		date.calendar,
		date.era,
		date.year,
		date.month,
		date.day,
		hours,
		minutes,
	)
		.toDate('Europe/Berlin')
		.getTime();
}
async function saveForm() {
	if (!canSave.value || savePending.value || !eventDate.value) return;
	pageError.value = null;
	let closeAt: number | null = null;
	if (closeDate.value) {
		if (!formState.closeTime) {
			pageError.value = {
				title: 'Choose a closing time',
				message:
					'Select a time or clear the closing date to leave the form open.',
			};
			return;
		}
		const [hourText, minuteText] = formState.closeTime.split(':');
		const hours = Number(hourText);
		const minutes = Number(minuteText);
		if (
			!Number.isInteger(hours) ||
			hours < 0 ||
			hours > 23 ||
			!Number.isInteger(minutes) ||
			minutes < 0 ||
			minutes > 59
		) {
			pageError.value = {
				title: 'Choose a valid closing time',
				message: 'Select a valid time in Europe/Berlin.',
			};
			return;
		}
		closeAt = calendarDateTimeToTimestamp(closeDate.value, hours, minutes);
		if (closeAt <= Date.now()) {
			pageError.value = {
				title: 'Choose a future closing time',
				message: 'The closing time must be later than now.',
			};
			return;
		}
	}
	const isActive = formState.isActive;
	const payload = {
		name: formState.name.trim(),
		eventDate: calendarDateToTimestamp(eventDate.value),
		closeAt,
		includeFood: formState.includeFood,
		includeSnacks: formState.includeSnacks,
		isActive,
		items: formState.items,
	};
	const signature = JSON.stringify(payload);
	if (formSaveUnconfirmed.value && formAttemptSignature.value !== signature) {
		pageError.value = {
			title: 'Earlier form save is unconfirmed',
			message:
				'Retry with the same details, or check the created forms list before changing them.',
		};
		return;
	}
	formAttemptSignature.value = signature;
	try {
		const result = await createForm({
			createToken: formCreateToken.value,
			...payload,
		});
		toast.add({
			title: result.duplicate
				? 'Preorder form already created — no duplicate'
				: isActive
					? 'Preorder form created'
					: 'Preorder form created inactive',
			description: isActive
				? undefined
				: 'Enable the form before sharing its public link.',
			color: isActive ? 'success' : 'warning',
		});
		resetForm();
		if (isActive) await copyFormLink(result.slug, 'Open');
	} catch (error) {
		const outcome = describeMutationFailure(
			error,
			'The connection failed before the server confirmed the save; the form may or may not have been created.',
		);
		if (outcome.unconfirmed) {
			formSaveUnconfirmed.value = outcome.message;
		} else {
			formSaveUnconfirmed.value = null;
			pageError.value = {
				title: 'Could not create preorder form',
				message: outcome.message,
			};
		}
	}
}
function resetForm() {
	formState.name = '';
	eventDate.value = undefined;
	closeDate.value = undefined;
	formState.closeTime = '18:00';
	formState.includeFood = false;
	formState.includeSnacks = false;
	formState.isActive = false;
	formState.items = [];
	for (const section of Object.keys(selectedProduct) as Section[])
		selectedProduct[section] = undefined;
	formCreateToken.value = createRequestId();
	formAttemptSignature.value = null;
	formSaveUnconfirmed.value = null;
}

const { mutate: createProduct, isPending: createProductPending } =
	useConvexMutation(api.products.create);
async function createInventoryProduct() {
	if (formSaveUnconfirmed.value) return;
	const price = parseProductMoney(newProduct.price);
	if (!newProduct.productname.trim() || price === undefined) {
		pageError.value = {
			title: 'Check the product details',
			message:
				'Enter a product name and a valid price with up to two decimal places.',
		};
		return;
	}
	const helperPriceInput = String(newProduct.helperPrice ?? '').trim();
	const helperPrice = helperPriceInput
		? parseProductMoney(helperPriceInput)
		: undefined;
	if (helperPriceInput && helperPrice === undefined) {
		pageError.value = {
			title: 'Check the helper price',
			message:
				'Enter a valid non-negative helper price or leave it empty.',
		};
		return;
	}
	if (helperPrice !== undefined && helperPrice > price) {
		pageError.value = {
			title: 'Check the helper price',
			message:
				'The helper price cannot be higher than the regular price.',
		};
		return;
	}
	const supplyCostInput = String(newProduct.supplyCost ?? '').trim();
	const supplyCost = supplyCostInput
		? parseProductMoney(supplyCostInput)
		: undefined;
	if (supplyCostInput && supplyCost === undefined) {
		pageError.value = {
			title: 'Check the supply cost',
			message:
				'Enter a valid non-negative supply cost or leave it empty.',
		};
		return;
	}
	pageError.value = null;
	try {
		const result = await createProduct({
			createToken: newProductCreateToken.value,
			productname: newProduct.productname.trim(),
			price,
			category: newProduct.category,
			supplier: newProduct.supplier,
			amount: newProduct.amount,
			...(helperPrice === undefined ? {} : { helperPrice }),
			...(supplyCost === undefined ? {} : { supplyCost }),
		});
		const createdId = result.productId;
		newProductUnconfirmed.value = null;
		newProductCreateToken.value = createRequestId();
		if (newProduct.category !== 'other') {
			if (newProduct.category === 'food') formState.includeFood = true;
			if (newProduct.category === 'snacks')
				formState.includeSnacks = true;
			formState.items.push({
				productId: createdId,
				section: newProduct.category,
			});
		}
		newProduct.productname = '';
		newProduct.price =
			newProduct.category === 'onigiri' && onigiriPricing.value
				? formatMoneyInput(onigiriPricing.value.price)
				: '';
		newProduct.helperPrice =
			newProduct.category === 'onigiri' &&
			onigiriPricing.value?.helperPrice !== undefined
				? formatMoneyInput(onigiriPricing.value.helperPrice)
				: '';
		newProduct.supplyCost = '';
		newProduct.amount = 0;
		toast.add({
			title: result.duplicate
				? 'Inventory product already created — no duplicate'
				: 'Inventory product created',
			color: 'success',
		});
	} catch (error) {
		const outcome = describeMutationFailure(
			error,
			'The connection failed before the server confirmed the create; the product may or may not have been created.',
		);
		if (outcome.unconfirmed) {
			newProductUnconfirmed.value = outcome.message;
		} else {
			newProductUnconfirmed.value = null;
			pageError.value = {
				title: 'Could not create product',
				message: outcome.message,
			};
		}
	}
}

const {
	data: forms,
	isPending: formsQueryPending,
	isDone: formsDone,
	isLoadingMore: formsLoadingMore,
	loadMore: loadMoreForms,
	error: formsError,
	reset: resetFormsQuery,
} = useConvexPaginatedQuery(api.preorders.listForms, formsQueryArgs, {
	numItems: 20,
});
const formsPending = computed(
	() => convexAuthLoading.value || formsQueryPending.value,
);
const selectedFormId = ref<Id<'preorderForms'> | null>(null);
const selectedForm = computed(() =>
	(forms.value ?? []).find(
		(form: { _id: Id<'preorderForms'> }) =>
			form._id === selectedFormId.value,
	),
);
const pendingActivationId = ref<Id<'preorderForms'> | null>(null);
const { mutate: setActive } = useConvexMutation(api.preorders.setActive);
async function toggleForm(formId: Id<'preorderForms'>, isActive: boolean) {
	pendingActivationId.value = formId;
	pageError.value = null;
	try {
		await setActive({ formId, isActive });
	} catch (error) {
		pageError.value = {
			title: 'Could not update form status',
			message: describeMutationFailure(
				error,
				'The connection failed before the server confirmed the update. Check the forms list before trying again.',
			).message,
		};
	} finally {
		pendingActivationId.value = null;
	}
}
const currentTime = ref(Date.now());
let formStatusTimer: ReturnType<typeof setInterval> | undefined;
onMounted(() => {
	formStatusTimer = setInterval(() => {
		currentTime.value = Date.now();
	}, 60_000);
});
onBeforeUnmount(() => {
	if (formStatusTimer) clearInterval(formStatusTimer);
});
function formStatus(form: {
	isActive: boolean;
	closeAt: number | null;
}): 'Open' | 'Closed' | 'Inactive' {
	if (!form.isActive) return 'Inactive';
	if (form.closeAt !== null && form.closeAt <= currentTime.value)
		return 'Closed';
	return 'Open';
}
async function copyFormLink(
	slug: string,
	status: 'Open' | 'Closed' | 'Inactive',
) {
	const configuredBase = runtimeConfig.public.siteUrl?.trim();
	const baseUrl = (configuredBase || window.location.origin).replace(
		/\/+$/,
		'',
	);
	const url = `${baseUrl}/preorder/${slug}`;
	try {
		await navigator.clipboard.writeText(url);
		toast.add({
			title: 'Public link copied',
			description:
				status === 'Open'
					? undefined
					: `This form is ${status.toLowerCase()} and will not accept orders.`,
			color: status === 'Open' ? 'success' : 'warning',
		});
	} catch {
		pageError.value = {
			title: 'Copy this public link',
			message:
				status === 'Open'
					? url
					: `${url}\nThis form is ${status.toLowerCase()} and will not accept orders.`,
		};
	}
}
function selectForm(formId: Id<'preorderForms'>) {
	selectedFormId.value = formId;
}
const formatDate = (timestamp: number) =>
	new Intl.DateTimeFormat('en', {
		dateStyle: 'medium',
		timeZone: 'Europe/Berlin',
	}).format(timestamp);
const formatDateTime = (timestamp: number) =>
	new Intl.DateTimeFormat('en', {
		dateStyle: 'medium',
		timeStyle: 'short',
		timeZone: 'Europe/Berlin',
	}).format(timestamp);
</script>
