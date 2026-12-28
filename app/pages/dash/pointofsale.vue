<template>
	<div class="mx-auto max-w-7xl space-y-6 px-4 py-6 sm:px-6 lg:px-8">
		<div>
			<h1 class="text-3xl font-semibold">Point of Sale</h1>
			<p class="mt-2 text-muted">
				Add products to the cart, review the order, then complete
				checkout.
			</p>
			<div class="mt-4">
				<UCheckbox
					v-model="isHelperCheckout"
					:disabled="isCheckingOut"
					label="Helper checkout"
				/>
				<p class="mt-1 text-sm text-muted">
					Products use their helper price when set; otherwise the
					regular price applies.
				</p>
			</div>
		</div>

		<UAlert
			v-if="checkoutError"
			:title="checkoutErrorTitle"
			:description="checkoutError"
			color="error"
			icon="i-lucide-circle-alert"
		>
			<template
				v-if="hasPendingCheckoutToken && !unresolvedCheckout"
				#actions
			>
				<UButton
					label="Discard unconfirmed checkout"
					color="neutral"
					variant="outline"
					class="min-h-11"
					:disabled="isCheckingOut"
					@click="askDiscardUnresolvedCheckout"
				/>
			</template>
		</UAlert>
		<UAlert
			v-else-if="isCheckingOut && !convexConnected"
			title="Connection lost"
			description="The checkout has not been confirmed yet. It will be sent automatically when the connection returns — keep this page open. If the connection does not come back, reloading is safe while retry protection is available: this browser keeps the checkout token, so rebuilding the exact same cart and completing checkout again cannot create a duplicate sale."
			color="warning"
			icon="i-lucide-wifi-off"
		/>
		<UAlert
			v-if="showUnresolvedCheckoutAlert"
			title="Earlier checkout unconfirmed"
			:description="unresolvedCheckoutDescription"
			color="warning"
			icon="i-lucide-triangle-alert"
		>
			<template #actions>
				<UButton
					label="Discard unconfirmed checkout"
					color="neutral"
					variant="outline"
					class="min-h-11"
					:disabled="isCheckingOut"
					@click="askDiscardUnresolvedCheckout"
				/>
			</template>
		</UAlert>
		<UAlert
			v-if="tokenStorageAvailable === false"
			title="Retry protection unavailable"
			description="This browser is not saving the checkout retry token, so reloading or closing this page during a checkout could record a sale twice. Keep this page open until checkout is confirmed."
			color="warning"
			icon="i-lucide-shield-alert"
		/>
		<UModal
			v-model:open="discardOpen"
			title="Discard unconfirmed checkout"
			:description="discardDescription"
			:ui="{ footer: 'justify-end' }"
		>
			<template #footer>
				<div class="flex flex-wrap justify-end gap-2">
					<UButton
						color="neutral"
						label="Cancel"
						:disabled="isCheckingOut"
						@click="discardOpen = false"
					/>
					<UButton
						color="error"
						label="Discard checkout token"
						icon="i-lucide-trash-2"
						class="min-h-11"
						:disabled="isCheckingOut"
						@click="confirmDiscardUnresolvedCheckout"
					/>
				</div>
			</template>
		</UModal>
		<Transition
			enter-active-class="transition duration-200 ease-out"
			enter-from-class="translate-y-2 opacity-0"
			enter-to-class="translate-y-0 opacity-100"
			leave-active-class="transition duration-150 ease-in"
			leave-from-class="translate-y-0 opacity-100"
			leave-to-class="translate-y-2 opacity-0"
		>
			<UAlert
				v-if="checkoutSuccess"
				:description="checkoutSuccess"
				color="success"
				icon="i-lucide-circle-check"
				role="status"
				class="pointer-events-none fixed inset-x-4 bottom-4 z-50 mx-auto max-w-md shadow-lg sm:inset-x-auto sm:right-6"
			/>
		</Transition>

		<div
			class="grid gap-6 lg:grid-cols-[minmax(0,1.4fr)_minmax(320px,0.8fr)]"
		>
			<section
				aria-labelledby="products-heading"
				class="space-y-4"
			>
				<div class="flex flex-wrap items-center justify-between gap-3">
					<h2
						id="products-heading"
						class="text-xl font-semibold"
					>
						Products
					</h2>
					<UToggleGroup
						:model-value="chipMode"
						:items="chipModeOptions"
						attached
						size="md"
						variant="outline"
						color="neutral"
						active-color="primary"
						active-variant="solid"
						aria-label="Category chip behaviour"
						@update:model-value="setChipMode($event)"
					/>
				</div>
				<div
					ref="chipsBar"
					class="sticky top-[var(--ui-header-height,4rem)] z-20 -mx-2 flex flex-wrap items-center gap-2 border-b border-muted bg-default/95 px-2 py-2 backdrop-blur"
					role="group"
					:aria-label="
						chipsScroll
							? 'Jump to a product category'
							: 'Filter products by category'
					"
				>
					<UButton
						v-for="option in categoryOptions"
						:key="option.value"
						class="min-h-11 px-3"
						:disabled="
							convexAuthLoading ||
							productsPending ||
							!convexAuthenticated
						"
						:variant="
							activeChip === option.value ? 'solid' : 'outline'
						"
						:color="
							activeChip === option.value ? 'primary' : 'neutral'
						"
						:aria-pressed="
							chipsScroll
								? undefined
								: activeChip === option.value
						"
						:aria-current="
							chipsScroll && activeChip === option.value
								? 'true'
								: undefined
						"
						@click="selectCategory(option.value)"
					>
						{{ option.label }}
					</UButton>
				</div>
				<div
					v-if="convexAuthLoading || productsPending"
					class="py-8 text-center"
				>
					Loading products…
				</div>
				<UAlert
					v-else-if="!convexAuthenticated"
					title="You are not connected to point of sale data"
					description="Sign in again to load products and enable checkout."
					color="error"
					icon="i-lucide-circle-alert"
				/>
				<UAlert
					v-else-if="productsError"
					title="Products could not be loaded"
					description="Please refresh and try again."
					color="error"
					icon="i-lucide-circle-alert"
				/>
				<UAlert
					v-else-if="!parsedProducts.success"
					title="Products could not be read"
					description="The product list response was not in the expected format. Refresh the page and try again."
					color="error"
					icon="i-lucide-circle-alert"
				/>
				<div
					v-else-if="availableProducts.length === 0"
					class="rounded-lg border p-4"
				>
					{{ emptyProductsMessage }}
				</div>
				<div
					v-else
					class="space-y-8"
				>
					<section
						v-for="group in productGroups"
						:key="group.category"
						:data-pos-category="group.category"
						:aria-labelledby="`pos-category-${group.category}`"
					>
						<h3
							:id="`pos-category-${group.category}`"
							class="mb-3 text-sm font-semibold tracking-wide text-muted uppercase"
						>
							{{ group.label }}
						</h3>
						<div class="grid grid-cols-2 gap-3 sm:grid-cols-3">
							<UButton
								v-for="product in group.products"
								:key="product._id"
								variant="outline"
								color="neutral"
								class="min-h-32 justify-start whitespace-normal p-0 text-left"
								:disabled="
									product.amount <=
										(cart[product._id] ?? 0) ||
									isCheckingOut
								"
								@click="addToCart(product)"
							>
								<div class="w-full p-4">
									<span
										class="block text-base font-semibold"
										>{{ product.productname }}</span
									>
									<span class="mt-1 block">{{
										formatCurrency(effectivePrice(product))
									}}</span>
									<span
										v-if="
											isHelperCheckout &&
											product.helperPrice === undefined
										"
										class="mt-1 block text-xs text-muted"
									>
										Regular price
									</span>
									<span class="mt-1 block text-sm text-muted">
										{{
											product.amount -
											(cart[product._id] ?? 0)
										}}
										in stock
									</span>
								</div>
							</UButton>
						</div>
					</section>
				</div>
				<div
					v-if="
						convexAuthenticated &&
						!productsPending &&
						!productsError &&
						!productsDone
					"
					class="flex justify-center"
				>
					<UButton
						:loading="loadingMoreProducts"
						:disabled="loadingMoreProducts"
						@click="() => loadMoreProducts()"
					>
						Load more products
					</UButton>
				</div>
			</section>

			<section
				aria-labelledby="cart-heading"
				class="h-fit rounded-xl border p-4 sm:p-5"
			>
				<div class="flex items-center justify-between gap-3">
					<h2
						id="cart-heading"
						class="text-xl font-semibold"
					>
						Review cart
					</h2>
					<UButton
						variant="ghost"
						color="neutral"
						:disabled="cartItems.length === 0 || isCheckingOut"
						@click="clearCart"
					>
						Clear cart
					</UButton>
				</div>

				<div
					v-if="cartItems.length === 0"
					class="py-8 text-center text-muted"
				>
					No products selected yet.
				</div>
				<ul
					v-else
					class="mt-4 divide-y"
				>
					<li
						v-for="item in cartItems"
						:key="item.product._id"
						class="flex items-center justify-between gap-3 py-4"
					>
						<div class="min-w-0">
							<p class="font-medium">
								{{ item.product.productname }}
							</p>
							<p class="text-sm text-muted">
								{{
									formatCurrency(effectivePrice(item.product))
								}}
								each ·
								{{
									formatCurrency(
										effectivePrice(item.product) *
											item.quantity,
									)
								}}
							</p>
							<p
								v-if="item.quantity <= item.product.amount"
								class="text-sm text-muted"
							>
								Leaves
								{{ item.product.amount - item.quantity }}
								in stock after checkout
							</p>
							<p
								v-else
								class="text-sm text-warning"
							>
								{{
									pendingCheckoutMatchesCart
										? 'Stock is below this quantity; retrying this same cart resolves the earlier checkout safely'
										: 'Not enough stock left for this quantity'
								}}
							</p>
						</div>
						<div class="flex shrink-0 items-center gap-2">
							<UButton
								aria-label="Remove one"
								variant="outline"
								color="neutral"
								class="h-11 w-11 justify-center text-lg"
								:disabled="isCheckingOut"
								@click="removeFromCart(item.product._id)"
							>
								−
							</UButton>
							<span class="min-w-6 text-center font-medium">{{
								item.quantity
							}}</span>
							<UButton
								aria-label="Add one"
								variant="outline"
								color="neutral"
								class="h-11 w-11 justify-center text-lg"
								:disabled="
									isCheckingOut ||
									item.quantity >= item.product.amount
								"
								@click="addToCart(item.product)"
							>
								+
							</UButton>
						</div>
					</li>
				</ul>

				<div
					class="mt-4 flex items-center justify-between border-t pt-4 text-lg font-semibold"
				>
					<span>Total</span>
					<span>{{ formatCurrency(cartTotal) }}</span>
				</div>
				<div
					class="mt-4 flex flex-wrap items-center justify-between gap-2"
				>
					<UBadge
						:color="isHelperCheckout ? 'warning' : 'neutral'"
						variant="subtle"
					>
						{{
							isHelperCheckout
								? 'Helper checkout pricing active'
								: 'Regular checkout pricing'
						}}
					</UBadge>
					<UButton
						class="min-h-12 w-full justify-center text-base sm:w-auto"
						:loading="isCheckingOut"
						:disabled="
							cartItems.length === 0 ||
							isCheckingOut ||
							!convexAuthenticated ||
							unresolvedCheckout ||
							shortfallBlocksCheckout
						"
						:aria-describedby="
							!convexAuthLoading && !convexAuthenticated
								? 'checkout-not-connected'
								: undefined
						"
						@click="completeCheckout"
					>
						Complete checkout
					</UButton>
				</div>
				<p
					v-if="!convexAuthLoading && !convexAuthenticated"
					id="checkout-not-connected"
					role="alert"
					class="mt-2 text-sm text-error"
				>
					Not connected — sign in again to complete checkout.
				</p>
			</section>
		</div>
	</div>
</template>

<script setup lang="ts">
import { api } from '#convex/api';
import { formatCurrency } from '~/utils/currency';
import { createRequestId } from '~/utils/requestId';
import {
	productArraySchema,
	productCategories,
} from '~/components/Inventory/types';
import type {
	ProductCategory,
	ProductSchema,
} from '~/components/Inventory/types';
import { productCategoryLabel } from '~/components/Inventory/format';
import type { Id } from '~~/convex/_generated/dataModel';

type CategoryFilter = 'all' | ProductCategory;

const categoryOptions: { label: string; value: CategoryFilter }[] = [
	{ label: 'All', value: 'all' },
	...productCategories,
];
const selectedCategory = ref<CategoryFilter>('all');

// Chips either scroll to a category section (default: switching category never
// reloads the catalogue) or filter the catalogue to it. The choice is per
// device and survives reloads.
type ChipMode = 'jump' | 'filter';
// A cookie instead of localStorage: the server then renders the saved mode, so
// the toggle never flashes the wrong state before hydration.
const chipModeCookie = useCookie<ChipMode>('pos-category-chip-mode', {
	default: () => 'jump',
	maxAge: 60 * 60 * 24 * 365,
	sameSite: 'lax',
});
const chipMode = computed<ChipMode>(() =>
	chipModeCookie.value === 'filter' ? 'filter' : 'jump',
);
// Both labels stay visible: the choice changes what a category chip does, not
// whether categories are shown.
const chipModeOptions = [
	{
		label: 'Jump',
		value: 'jump',
		class: 'min-h-11 px-4',
		title: 'Chips scroll to that category and keep the other categories visible',
	},
	{
		label: 'Filter',
		value: 'filter',
		class: 'min-h-11 px-4',
		title: 'Chips show only that category',
	},
];
const chipsScroll = computed(() => chipMode.value === 'jump');

// A single-select toggle group emits `undefined` when the active item is
// clicked again; that is a deselect, not a change of behaviour.
function setChipMode(value: unknown) {
	if (value !== 'jump' && value !== 'filter') return;
	chipModeCookie.value = value;
	// Filter mode starts from the complete catalogue instead of inheriting a
	// category the operator picked while jumping.
	if (value === 'filter') selectedCategory.value = 'all';
}

// The sticky bar's height is the scroll offset, so it stays visible and never
// covers the heading it jumped to (it wraps on narrow screens).
const chipsBar = useTemplateRef<HTMLElement>('chipsBar');
const visibleCategory = ref<CategoryFilter>('all');
const activeChip = computed(() =>
	chipsScroll.value ? visibleCategory.value : selectedCategory.value,
);
const selectedCategoryLabel = computed(() =>
	selectedCategory.value === 'all'
		? ''
		: productCategoryLabel(selectedCategory.value),
);
const emptyProductsMessage = computed(() =>
	selectedCategory.value === 'all' || chipsScroll.value
		? 'No products are available.'
		: `No ${selectedCategoryLabel.value} products are available.`,
);

const { isLoading: convexAuthLoading, isAuthenticated: convexAuthenticated } =
	useAppConvexAuth();
const connection = useConvexConnectionState();
// Assume connected while the state is unknown: vue-convex defaults its own
// helper to false, which would show a false "Connection lost" warning before
// the client has ever subscribed.
const convexConnected = computed(
	() => connection.state.value?.isWebSocketConnected ?? true,
);
const productsQueryArgs = computed(() => {
	if (convexAuthLoading.value || !convexAuthenticated.value) return 'skip';
	if (chipsScroll.value || selectedCategory.value === 'all') return {};
	return { category: selectedCategory.value };
});
const {
	data: products,
	isPending: productsPending,
	isDone: productsDone,
	isLoadingMore: loadingMoreProducts,
	loadMore: loadMoreProducts,
	error: productsError,
} = useConvexPaginatedQuery(api.products.listForPos, productsQueryArgs, {
	numItems: 200,
});

const parsedProducts = computed(() =>
	productArraySchema.safeParse(products.value),
);
const availableProducts = computed(() =>
	parsedProducts.value.success ? parsedProducts.value.data : [],
);
const productGroups = computed(() =>
	(['onigiri', 'food', 'snacks', 'other'] as ProductCategory[])
		.map((category) => ({
			category,
			label: productCategoryLabel(category),
			products: availableProducts.value.filter(
				(product) => product.category === category,
			),
		}))
		.filter((group) => group.products.length > 0),
);
const cart = ref<Record<string, number>>({});
// Product snapshots for cart lines: switching the category filter drops other
// products from the query, but a cart line must keep its name, price, and
// stock until checkout.
const cartProducts = ref<Record<string, ProductSchema>>({});
const isHelperCheckout = ref(false);
const cartItems = computed(() =>
	Object.entries(cart.value).flatMap(([id, quantity]) => {
		const product = cartProducts.value[id];
		return quantity > 0 && product ? [{ product, quantity }] : [];
	}),
);
watch(availableProducts, (products) => {
	for (const product of products) {
		if (cart.value[product._id] !== undefined) {
			cartProducts.value[product._id] = product;
		}
	}
});
// Snapshot updates from the visible list stop at the category boundary: in
// filter mode a cart line whose category is not shown keeps its old snapshot.
// A dedicated subscription keeps every cart line's price and stock current.
const cartProductIds = computed(() =>
	Object.entries(cart.value)
		.filter(([, quantity]) => quantity > 0)
		.map(([id]) => id as Id<'products'>),
);
const cartRefreshArgs = computed(() => {
	if (
		convexAuthLoading.value ||
		!convexAuthenticated.value ||
		cartProductIds.value.length === 0
	) {
		return 'skip';
	}
	return { ids: cartProductIds.value };
});
const { data: refreshedCartProducts } = useConvexQuery(
	api.products.byIds,
	cartRefreshArgs,
	{ server: false },
);
watch(
	refreshedCartProducts,
	(products) => {
		const parsed = productArraySchema.safeParse(products);
		if (!parsed.success) return;
		for (const product of parsed.data) {
			if (cart.value[product._id] !== undefined) {
				cartProducts.value[product._id] = product;
			}
		}
	},
	{ immediate: true },
);
const cartTotalCents = computed(() =>
	cartItems.value.reduce(
		(total, item) =>
			total +
			Math.round(effectivePrice(item.product) * 100) * item.quantity,
		0,
	),
);
const cartTotal = computed(() => cartTotalCents.value / 100);
const hasStockShortfall = computed(() =>
	cartItems.value.some((item) => item.quantity > item.product.amount),
);
function effectivePrice(product: { price: number; helperPrice?: number }) {
	const price =
		isHelperCheckout.value && product.helperPrice !== undefined
			? product.helperPrice
			: product.price;
	return Math.round(price * 100) / 100;
}

function addToCart(product: ProductSchema) {
	const quantity = cart.value[product._id] ?? 0;
	if (quantity >= product.amount) return;
	cartProducts.value[product._id] = product;
	cart.value[product._id] = quantity + 1;
	checkoutErrorTitle.value = '';
	checkoutError.value = '';
	checkoutSuccess.value = '';
}

function removeFromCart(id: string) {
	const quantity = cart.value[id] ?? 0;
	if (quantity <= 1) cart.value[id] = 0;
	else cart.value[id] = quantity - 1;
	checkoutErrorTitle.value = '';
	checkoutError.value = '';
	checkoutSuccess.value = '';
}

function clearCart() {
	cart.value = {};
	cartProducts.value = {};
	isHelperCheckout.value = false;
	checkoutErrorTitle.value = '';
	checkoutError.value = '';
	checkoutSuccess.value = '';
}

function prefersReducedMotion() {
	return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

function headerHeight() {
	const header = document.querySelector('header');
	return header instanceof HTMLElement ? header.offsetHeight : 0;
}

function scrollToSection(id: string) {
	const target = document.getElementById(id);
	if (!target) return;
	const barHeight = chipsBar.value?.getBoundingClientRect().height ?? 0;
	// Reserve the header too: jumping to a section near the top brings the
	// sticky header back into view.
	const top =
		target.getBoundingClientRect().top +
		window.scrollY -
		headerHeight() -
		barHeight -
		12;
	window.scrollTo({
		top: Math.max(0, top),
		behavior: prefersReducedMotion() ? 'auto' : 'smooth',
	});
}

function selectCategory(value: CategoryFilter) {
	if (!chipsScroll.value) {
		selectedCategory.value = value;
		return;
	}
	visibleCategory.value = value;
	if (value === 'all') {
		window.scrollTo({
			top: 0,
			behavior: prefersReducedMotion() ? 'auto' : 'smooth',
		});
		return;
	}
	scrollToSection(`pos-category-${value}`);
}

// Scroll mode keeps the active chip in step with the section in view, so the
// chips stay a position indicator rather than a one-off jump.
function updateVisibleCategory() {
	if (!chipsScroll.value) return;
	const sections = Array.from(
		document.querySelectorAll<HTMLElement>('[data-pos-category]'),
	);
	const barHeight =
		headerHeight() +
		(chipsBar.value?.getBoundingClientRect().height ?? 0) +
		24;
	let current: CategoryFilter = 'all';
	for (const section of sections) {
		if (section.getBoundingClientRect().top > barHeight) break;
		current = section.dataset.posCategory as CategoryFilter;
	}
	// Near the bottom the last sections cannot reach the top, so highlight the
	// last one instead of leaving the chip on a section already scrolled past.
	if (
		window.innerHeight + window.scrollY >=
		document.documentElement.scrollHeight - 2
	) {
		const last = sections.at(-1)?.dataset.posCategory;
		if (last) current = last as CategoryFilter;
	}
	visibleCategory.value = current;
}

onMounted(() => {
	window.addEventListener('scroll', updateVisibleCategory, {
		passive: true,
	});
	updateVisibleCategory();
});

onBeforeUnmount(() => {
	window.removeEventListener('scroll', updateVisibleCategory);
});

watch(productGroups, () => updateVisibleCategory());

const { mutate: checkout } = useConvexMutation(api.transactions.checkout);
const isCheckingOut = ref(false);
const checkoutError = ref('');
const checkoutErrorTitle = ref('');
const checkoutSuccess = ref('');

// A checkout attempt is identified by a token the server keys sales on
// (sales.by_checkoutId). The token lives in localStorage together with the
// cart signature it was created for, so a retry after an interrupted
// checkout — even after a reload, closing the tab, or restarting the browser —
// is recognized by the server as the same sale instead of deducting stock
// twice. It stays stored until the checkout is confirmed or explicitly
// discarded. A different cart cannot start a new sale until the earlier
// attempt is discarded.
const CHECKOUT_TOKEN_STORAGE_KEY = 'pos-checkout-token';

type StoredCheckoutItem = {
	productName: string;
	quantity: number;
};

type StoredCheckoutToken = {
	signature: string;
	checkoutId: string;
	items: StoredCheckoutItem[];
};

const cartSignature = computed(
	() =>
		cartItems.value
			.map((item) => `${item.product._id}:${item.quantity}`)
			.sort()
			.join('|') + `|isHelper:${isHelperCheckout.value}`,
);

function readStoredCheckoutToken(): StoredCheckoutToken | null {
	if (!import.meta.client) return null;
	try {
		const raw = window.localStorage.getItem(CHECKOUT_TOKEN_STORAGE_KEY);
		if (!raw) return null;
		const parsed: unknown = JSON.parse(raw);
		if (typeof parsed !== 'object' || parsed === null) return null;
		const { signature, checkoutId, items } = parsed as Record<
			string,
			unknown
		>;
		if (
			typeof signature !== 'string' ||
			typeof checkoutId !== 'string' ||
			signature.length === 0 ||
			checkoutId.length === 0 ||
			!Array.isArray(items) ||
			items.length === 0
		) {
			return null;
		}
		const parsedItems: StoredCheckoutItem[] = [];
		for (const item of items) {
			if (typeof item !== 'object' || item === null) return null;
			const { productName, quantity } = item as Record<string, unknown>;
			if (
				typeof productName !== 'string' ||
				productName.length === 0 ||
				typeof quantity !== 'number' ||
				!Number.isInteger(quantity) ||
				quantity <= 0
			) {
				return null;
			}
			parsedItems.push({ productName, quantity });
		}
		return { signature, checkoutId, items: parsedItems };
	} catch {
		return null;
	}
}

function writeStoredCheckoutToken(token: StoredCheckoutToken): boolean {
	if (!import.meta.client) return false;
	try {
		window.localStorage.setItem(
			CHECKOUT_TOKEN_STORAGE_KEY,
			JSON.stringify(token),
		);
		return true;
	} catch {
		// localStorage can be unavailable (e.g. strict privacy settings).
		// Checkout still works with an in-memory token; only reload protection
		// for an interrupted checkout is lost — surfaced via an alert.
		return false;
	}
}

function clearStoredCheckoutToken() {
	if (!import.meta.client) return;
	try {
		window.localStorage.removeItem(CHECKOUT_TOKEN_STORAGE_KEY);
	} catch {
		// Nothing depends on removal succeeding.
	}
}

function describeCheckoutError(error: unknown): {
	title: string;
	message: string;
	definitive: boolean;
} {
	// The Convex client rejects a mutation only with a server result; a lost
	// connection keeps the checkout pending (and retried) instead. A server
	// rejection carries Convex's mutation prefix, aborts the whole transaction,
	// and records nothing. Anything else is not proven to be a server result.
	const message = error instanceof Error ? error.message : String(error);
	const serverMatch = /\[CONVEX M\([^)]*\)\]\s*([^\n]+)/.exec(message);
	if (serverMatch) {
		const rawReason = serverMatch[1]?.trim() ?? '';
		const reason =
			/^Uncaught Error:\s*(.+)$/.exec(rawReason)?.[1]?.trim() ??
			rawReason;
		return {
			title: 'Checkout rejected — nothing was recorded',
			message: `${reason || 'The server rejected the checkout'}. The cart was not changed.`,
			definitive: true,
		};
	}
	// Anything else cannot be attributed to the server: do not claim either
	// outcome.
	return {
		title: 'Checkout unconfirmed — the sale may or may not be recorded',
		message:
			'The checkout result did not arrive. Do not change the cart: the retry token is kept until this checkout is confirmed or discarded, and completing checkout again with this same cart is safe — if the sale was already recorded, it is not duplicated. Check the sales records before discarding this attempt.',
		definitive: false,
	};
}

// Mirrors the unresolved checkout token (which is persisted in localStorage,
// not reactive) so the UI can warn and require an explicit discard whenever
// the current cart is no longer the one the token was created for — e.g.
// after a reload with an empty cart, or after the cart changed following an
// ambiguous failure.
const tokenStorageAvailable = ref<boolean | null>(null);
const pendingCheckoutToken = ref<StoredCheckoutToken | null>(null);
const discardOpen = ref(false);
const hasPendingCheckoutToken = computed(
	() => pendingCheckoutToken.value !== null,
);
const pendingCheckoutMatchesCart = computed(
	() =>
		pendingCheckoutToken.value !== null &&
		pendingCheckoutToken.value.signature === cartSignature.value,
);
const unresolvedCheckout = computed(
	() =>
		pendingCheckoutToken.value !== null &&
		pendingCheckoutToken.value.signature !== cartSignature.value,
);
// An unresolved same-cart token may mean the sale already deducted stock. Its
// replay is idempotent on the server, so shortfall must not block resolving it.
const shortfallBlocksCheckout = computed(
	() => hasStockShortfall.value && !pendingCheckoutMatchesCart.value,
);
const showUnresolvedCheckoutAlert = computed(
	() =>
		pendingCheckoutToken.value !== null &&
		!isCheckingOut.value &&
		(unresolvedCheckout.value || !checkoutError.value),
);
const unresolvedCheckoutDescription = computed(() => {
	const retention =
		tokenStorageAvailable.value === false
			? 'Its retry token is kept only in this open page.'
			: 'Its retry token is saved in this browser until checkout is confirmed or discarded.';
	return unresolvedCheckout.value
		? `An earlier checkout attempt was interrupted before its result arrived — it may or may not have been recorded. ${retention} Rebuild the exact same cart and complete checkout again to resolve it safely. Check the sales records before discarding this attempt to check out a different cart.`
		: `An earlier checkout attempt was interrupted before its result arrived — it may or may not have been recorded. ${retention} Completing checkout again with this same cart resolves it safely. Check the sales records before discarding this attempt.`;
});
const discardDescription = computed(() => {
	const token = pendingCheckoutToken.value;
	if (!token) return '';
	const items = token.items
		.map((item) => `${item.productName} × ${item.quantity}`)
		.join(', ');
	return `This discards the retry token for the earlier unconfirmed checkout: ${items}. If that checkout was recorded, checking out these items again can record a duplicate sale and stock deduction. Check the sales records before discarding.`;
});

function syncPendingCheckoutToken() {
	const stored = readStoredCheckoutToken();
	pendingCheckoutToken.value = stored;
	if (!stored) discardOpen.value = false;
}

function handleCheckoutTokenStorageEvent(event: StorageEvent) {
	if (event.key === null || event.key === CHECKOUT_TOKEN_STORAGE_KEY) {
		syncPendingCheckoutToken();
	}
}

onMounted(() => {
	syncPendingCheckoutToken();
	window.addEventListener('storage', handleCheckoutTokenStorageEvent);
});

onBeforeUnmount(() => {
	window.removeEventListener('storage', handleCheckoutTokenStorageEvent);
});

function askDiscardUnresolvedCheckout() {
	if (isCheckingOut.value || !hasPendingCheckoutToken.value) return;
	discardOpen.value = true;
}

function discardUnresolvedCheckout() {
	clearStoredCheckoutToken();
	pendingCheckoutToken.value = null;
	discardOpen.value = false;
	checkoutErrorTitle.value = '';
	checkoutError.value = '';
}

function confirmDiscardUnresolvedCheckout() {
	if (isCheckingOut.value) return;
	discardUnresolvedCheckout();
}

// Serialize token selection across tabs when the browser supports Web Locks;
// without it, the fresh storage read below still avoids overwriting an
// unresolved token written outside this tab's storage listener.
async function withCheckoutTokenLock<T>(task: () => T): Promise<T> {
	if (!import.meta.client || typeof navigator.locks?.request !== 'function') {
		return task();
	}
	return await navigator.locks.request(
		`${CHECKOUT_TOKEN_STORAGE_KEY}-lock`,
		() => task(),
	);
}

async function completeCheckout() {
	if (
		isCheckingOut.value ||
		cartItems.value.length === 0 ||
		shortfallBlocksCheckout.value ||
		unresolvedCheckout.value
	) {
		return;
	}
	isCheckingOut.value = true;
	checkoutErrorTitle.value = '';
	checkoutError.value = '';
	checkoutSuccess.value = '';
	const signature = cartSignature.value;
	try {
		let token: StoredCheckoutToken | null;
		try {
			token = await withCheckoutTokenLock(() => {
				const stored =
					readStoredCheckoutToken() ?? pendingCheckoutToken.value;
				if (stored && stored.signature !== signature) {
					pendingCheckoutToken.value = stored;
					return null;
				}
				const next: StoredCheckoutToken =
					stored && stored.signature === signature
						? stored
						: {
								signature,
								checkoutId: createRequestId(),
								items: cartItems.value.map(
									({ product, quantity }) => ({
										productName: product.productname,
										quantity,
									}),
								),
							};
				// Persist the token before the request so a page reload during
				// the checkout keeps the retry idempotent. Keep it in memory too
				// when browser storage is unavailable so retrying on this page
				// reuses the id.
				tokenStorageAvailable.value = writeStoredCheckoutToken(next);
				pendingCheckoutToken.value = next;
				return next;
			});
		} catch {
			// No checkout request was sent; leave any stored retry token intact.
			checkoutErrorTitle.value =
				'Checkout could not start — nothing was recorded';
			checkoutError.value =
				'The checkout request was not sent. Please try again.';
			return;
		}
		if (!token) return;
		const result = await checkout({
			checkoutId: token.checkoutId,
			isHelper: isHelperCheckout.value,
			expectedTotal: cartTotal.value,
			items: cartItems.value.map(({ product, quantity }) => ({
				productId: product._id as Id<'products'>,
				quantity,
			})),
		});
		clearCart();
		clearStoredCheckoutToken();
		pendingCheckoutToken.value = null;
		// Assigned last so nothing cleared above can hide the confirmation.
		checkoutSuccess.value = `Checkout complete. Sale total: ${formatCurrency(result.total)}${result.duplicate ? ' (already recorded)' : ''}.`;
	} catch (error) {
		const { title, message, definitive } = describeCheckoutError(error);
		if (definitive) {
			clearStoredCheckoutToken();
			pendingCheckoutToken.value = null;
		}
		checkoutErrorTitle.value = title;
		checkoutError.value = message;
	} finally {
		isCheckingOut.value = false;
	}
}
</script>
