<template>
	<UCard>
		<template #header>
			<div class="flex flex-wrap items-center justify-between gap-3">
				<h2 class="text-xl font-semibold">
					Preorders — {{ formName }}
				</h2>
				<div class="flex flex-wrap items-center justify-end gap-2">
					<UButton
						color="neutral"
						variant="outline"
						icon="i-lucide-download"
						class="min-h-11"
						:disabled="exporting !== null || !canExportTotals"
						@click="downloadTotalsCsv"
						>Download totals CSV</UButton
					>
					<UButton
						color="neutral"
						variant="outline"
						icon="i-lucide-download"
						class="min-h-11"
						:loading="exporting === 'orders'"
						:disabled="exporting !== null || !canExportOrders"
						@click="downloadOrdersCsv"
						>Download orders CSV</UButton
					>
					<UButton
						color="neutral"
						variant="ghost"
						icon="i-lucide-x"
						class="min-h-11 min-w-11 justify-center"
						aria-label="Close preorder review"
						@click="emit('close')"
					/>
				</div>
			</div>
		</template>
		<div class="grid gap-8 lg:grid-cols-2">
			<section>
				<h3 class="mb-1 font-semibold">Preparation totals</h3>
				<p class="mb-3 text-sm text-muted">
					Supply costs are per-form snapshots from creation. Edit an
					item to correct a missing or outdated cost for this form
					only.
				</p>
				<p
					v-if="
						preparationTotals?.length &&
						!preparationPending &&
						!preparationError
					"
					class="mb-3 text-sm text-muted"
				>
					Supply cost total:
					<strong v-if="allSupplyCostsKnown">{{
						formatCurrency(totalSupplyCost)
					}}</strong>
					<strong v-else
						>Incomplete — {{ formatCurrency(knownSupplyCost) }} for
						items with known costs</strong
					>
				</p>
				<div
					v-if="preparationPending"
					class="text-sm text-muted"
				>
					Loading quantities…
				</div>
				<div
					v-else-if="preparationError"
					class="space-y-2"
				>
					<UAlert
						title="Preparation totals could not be loaded"
						description="Retry to load quantities for this form."
						color="error"
						icon="i-lucide-circle-alert"
					/>
					<UButton
						variant="outline"
						:loading="preparationRetrying"
						:disabled="preparationRetrying"
						@click="retryPreparationTotals"
						>Retry preparation totals</UButton
					>
				</div>
				<p
					v-else-if="!preparationTotals?.length"
					class="text-sm text-muted"
				>
					No items are configured for this form.
				</p>
				<ul
					v-else
					class="divide-y rounded-lg border"
				>
					<li
						v-for="item in preparationTotals"
						:key="item.productId"
						class="flex items-center justify-between gap-3 px-4 py-3"
					>
						<div class="min-w-0">
							<p>{{ item.productName }}</p>
							<p class="text-sm text-muted">
								<span v-if="item.unitSupplyCost !== null">
									{{ formatCurrency(item.unitSupplyCost) }}
									each ·
									{{
										formatCurrency(
											item.totalSupplyCost ?? 0,
										)
									}}
									total
								</span>
								<span v-else>Supply cost unknown</span>
							</p>
						</div>
						<div class="flex shrink-0 items-center gap-1">
							<UButton
								color="neutral"
								variant="ghost"
								size="sm"
								icon="i-lucide-pencil"
								class="min-h-11"
								:aria-label="
									item.unitSupplyCost === null
										? `Set cost for ${item.productName}`
										: `Edit cost for ${item.productName}`
								"
								@click="requestSupplyCostEdit(item)"
								>{{
									item.unitSupplyCost === null
										? 'Set cost'
										: 'Edit cost'
								}}</UButton
							>
							<UBadge
								color="primary"
								variant="subtle"
								>{{ item.totalQuantity }}</UBadge
							>
						</div>
					</li>
				</ul>
			</section>
			<section>
				<h3 class="mb-3 font-semibold">Submitted orders</h3>
				<div
					v-if="submissionsPending"
					class="text-sm text-muted"
				>
					Loading orders…
				</div>
				<div
					v-else-if="submissionsError && !submissions?.length"
					class="space-y-2"
				>
					<UAlert
						title="Submitted orders could not be loaded"
						description="Retry to load the preorder submissions for this form."
						color="error"
						icon="i-lucide-circle-alert"
					/>
					<UButton
						variant="outline"
						:disabled="submissionsPending"
						@click="resetSubmissionsQuery"
						>Retry submitted orders</UButton
					>
				</div>
				<p
					v-else-if="!submissions?.length"
					class="text-sm text-muted"
				>
					No preorders have been submitted yet.
				</p>
				<div
					v-else
					class="space-y-3"
				>
					<UCard
						v-for="submission in submissions"
						:key="submission._id"
						variant="subtle"
					>
						<div
							class="flex flex-wrap items-start justify-between gap-2"
						>
							<div>
								<p class="font-medium">
									{{ submission.firstName }}
									{{ submission.lastName }}
								</p>
								<p class="text-sm text-muted">
									Helper (self-declared):
									{{ submission.isHelper ? 'Yes' : 'No' }}
								</p>
							</div>
							<div class="flex items-start gap-2">
								<UButton
									color="error"
									icon="i-lucide-trash-2"
									size="xs"
									variant="ghost"
									class="min-h-11 shrink-0"
									:aria-label="
										'Remove the order from ' +
										submission.firstName +
										' ' +
										submission.lastName
									"
									:disabled="pendingRemovalId !== null"
									@click="
										requestSubmissionRemoval(submission)
									"
									>Remove</UButton
								>
								<time class="text-xs text-muted">{{
									formatDateTime(submission._creationTime)
								}}</time>
							</div>
						</div>
						<ul class="mt-3 space-y-1 text-sm">
							<li
								v-for="item in submission.items"
								:key="item._id"
							>
								{{ item.productName }} × {{ item.quantity }}
							</li>
						</ul>
					</UCard>
				</div>
				<div
					v-if="submissionsError && submissions?.length"
					class="mt-3 space-y-2"
				>
					<UAlert
						title="Additional orders could not be loaded"
						description="An error occurred while loading more orders. The orders already loaded are kept; reloading starts again from the first page."
						color="error"
						icon="i-lucide-circle-alert"
					/>
					<UButton
						variant="outline"
						:disabled="loadingMoreSubmissions"
						@click="() => resetSubmissionsQuery()"
						>Reload orders from the first page</UButton
					>
				</div>
				<div
					v-if="
						!submissionsDone &&
						!submissionsPending &&
						!submissionsError
					"
					class="mt-3"
				>
					<UButton
						variant="outline"
						:loading="loadingMoreSubmissions"
						:disabled="loadingMoreSubmissions"
						@click="() => loadMoreSubmissions()"
						>Load more orders</UButton
					>
				</div>
			</section>
		</div>
	</UCard>

	<UModal
		:open="supplyCostTarget !== null"
		title="Edit supply cost"
		@update:open="
			(open: boolean) => {
				if (!open) closeSupplyCostModal();
			}
		"
	>
		<template #description>
			<span v-if="supplyCostTarget">
				Set the per-item supply cost snapshot for
				<span class="font-medium">{{
					supplyCostTarget.productName
				}}</span>
				on this form. This does not change the inventory product or
				other forms. Leave empty to mark the cost as unknown.
			</span>
		</template>
		<template #body>
			<div class="space-y-3">
				<UFormField
					label="Supply cost per item"
					:error="supplyCostValidationError || undefined"
				>
					<UInput
						v-model="supplyCostInput"
						inputmode="decimal"
						placeholder="0,00"
						trailing-icon="i-lucide-euro"
						autofocus
						class="min-h-11"
						:disabled="pendingSupplyCostId !== null"
						@keydown.enter.prevent="saveSupplyCost"
					/>
				</UFormField>
				<UAlert
					v-if="supplyCostError"
					title="Could not update supply cost"
					:description="supplyCostErrorMessage"
					color="error"
					icon="i-lucide-circle-alert"
				/>
			</div>
		</template>
		<template #footer>
			<div class="flex flex-wrap justify-end gap-2">
				<UButton
					color="neutral"
					label="Cancel"
					class="min-h-11"
					:disabled="pendingSupplyCostId !== null"
					@click="closeSupplyCostModal"
				/>
				<UButton
					color="primary"
					label="Save cost"
					class="min-h-11"
					:loading="pendingSupplyCostId !== null"
					:disabled="pendingSupplyCostId !== null"
					@click="saveSupplyCost"
				/>
			</div>
		</template>
	</UModal>

	<UModal
		:open="submissionToRemove !== null"
		title="Remove preorder"
		@update:open="
			(open: boolean) => {
				if (!open && pendingRemovalId === null)
					submissionToRemove = null;
			}
		"
	>
		<template #description>
			<div class="space-y-2">
				<p>
					This permanently removes the preorder from
					<span class="font-medium"
						>{{ submissionToRemove?.firstName }}
						{{ submissionToRemove?.lastName }}</span
					>
					({{ quantityLabel(removalTargetQuantity) }}). Preparation
					totals are reduced accordingly:
				</p>
				<ul class="list-disc pl-5">
					<li
						v-for="item in submissionToRemove?.items"
						:key="item._id"
					>
						{{ item.productName }} × {{ item.quantity }}
					</li>
				</ul>
				<p>This cannot be undone.</p>
			</div>
		</template>
		<template #body>
			<UAlert
				v-if="removalError"
				title="Could not remove the preorder"
				:description="removalErrorMessage"
				color="error"
				icon="i-lucide-circle-alert"
			/>
		</template>
		<template #footer>
			<div class="flex flex-wrap justify-end gap-2">
				<UButton
					color="neutral"
					label="Cancel"
					:disabled="pendingRemovalId !== null"
					@click="submissionToRemove = null"
				/>
				<UButton
					color="error"
					:loading="pendingRemovalId !== null"
					:disabled="pendingRemovalId !== null"
					label="Remove preorder"
					@click="confirmSubmissionRemoval"
				/>
			</div>
		</template>
	</UModal>
</template>

<script setup lang="ts">
import { api } from '#convex/api';
import type { Id } from '~~/convex/_generated/dataModel';
import { parseProductMoney } from '~/components/Inventory/types';
import { formatCurrency, formatMoneyInput } from '~/utils/currency';
import { describeMutationFailure } from '~/utils/mutationOutcome';
import {
	buildPreorderOrdersCsv,
	buildPreorderTotalsCsv,
	downloadCsv,
	preorderCsvFilename,
} from '~/utils/csv';

const props = defineProps<{
	formId: Id<'preorderForms'>;
	formName?: string;
}>();
const emit = defineEmits<{ close: [] }>();
const toast = useToast();
const allSupplyCostsKnown = computed(
	() =>
		preparationTotals.value?.every(
			(item) => item.totalSupplyCost !== null,
		) ?? false,
);
const knownSupplyCost = computed(
	() =>
		preparationTotals.value?.reduce(
			(sum, item) => sum + (item.totalSupplyCost ?? 0),
			0,
		) ?? 0,
);
const totalSupplyCost = computed(() => knownSupplyCost.value);

const reviewArgs = computed(() => ({ formId: props.formId }));
// Changing this tick changes the args object (and so vue-convex's serialized
// subscription key), which opens a fresh subscription for the same form ID.
const preparationRetryTick = ref(0);
const preparationRetrying = ref(false);
const preparationArgs = computed(() => ({
	formId: props.formId,
	retryNonce: preparationRetryTick.value,
}));
function retryPreparationTotals() {
	if (preparationRetrying.value) return;
	preparationRetrying.value = true;
	preparationRetryTick.value++;
}

const {
	data: submissions,
	isPending: submissionsPending,
	isDone: submissionsDone,
	isLoadingMore: loadingMoreSubmissions,
	loadMore: loadMoreSubmissions,
	error: submissionsError,
	reset: resetSubmissionsQuery,
} = useConvexPaginatedQuery(api.preorders.listSubmissions, reviewArgs, {
	numItems: 25,
});
const {
	data: preparationTotals,
	isPending: preparationPending,
	error: preparationError,
} = useConvexQuery(api.preorders.preparationTotals, preparationArgs, {
	server: false,
});
watch(
	[preparationPending, preparationError, preparationTotals],
	([pending, error, data]) => {
		if (!preparationRetrying.value || pending) return;
		if (error || data !== undefined) preparationRetrying.value = false;
	},
);
watch(
	() => props.formId,
	() => {
		preparationRetrying.value = false;
	},
);

type ReviewSubmission = {
	_id: Id<'preorderSubmissions'>;
	_creationTime: number;
	firstName: string;
	lastName: string;
	isHelper: boolean;
	items: {
		_id: Id<'preorderSubmissionItems'>;
		productName: string;
		quantity: number;
	}[];
};
function quantityLabel(count: number) {
	return `${count} ${count === 1 ? 'item' : 'items'}`;
}
const submissionToRemove = ref<ReviewSubmission | null>(null);
function submissionTotalQuantity(submission: ReviewSubmission) {
	return submission.items.reduce((total, item) => total + item.quantity, 0);
}
const removalTargetQuantity = computed(() =>
	submissionToRemove.value
		? submissionTotalQuantity(submissionToRemove.value)
		: 0,
);
const pendingRemovalId = ref<Id<'preorderSubmissions'> | null>(null);
const { mutate: removeSubmission, error: removalError } = useConvexMutation(
	api.preorders.removeSubmission,
);
const removalErrorMessage = computed(() => {
	if (!removalError.value) return '';
	return describeMutationFailure(
		removalError.value,
		'The connection failed before the server confirmed the removal. Check the preorder list before trying again.',
	).message;
});
function requestSubmissionRemoval(submission: ReviewSubmission) {
	removalError.value = null;
	submissionToRemove.value = submission;
}
async function confirmSubmissionRemoval() {
	const submission = submissionToRemove.value;
	if (!submission || pendingRemovalId.value !== null) return;
	pendingRemovalId.value = submission._id;
	removalError.value = null;
	try {
		await removeSubmission({ submissionId: submission._id });
		submissionToRemove.value = null;
		toast.add({
			title: 'Preorder removed',
			description: `Removed ${submission.firstName} ${submission.lastName} (${quantityLabel(submissionTotalQuantity(submission))}) from ${props.formName ?? 'the form'}.`,
			color: 'success',
		});
	} catch {
		// Keep the confirmation open so the operator can retry.
	} finally {
		pendingRemovalId.value = null;
	}
}

type SupplyCostTarget = {
	productId: Id<'products'>;
	productName: string;
	unitSupplyCost: number | null;
};
const supplyCostTarget = ref<SupplyCostTarget | null>(null);
const supplyCostInput = ref('');
const supplyCostValidationError = ref<string | null>(null);
const pendingSupplyCostId = ref<Id<'products'> | null>(null);
const { mutate: updateFormItemSupplyCost, error: supplyCostError } =
	useConvexMutation(api.preorders.updateFormItemSupplyCost);
const supplyCostErrorMessage = computed(() => {
	if (!supplyCostError.value) return '';
	return describeMutationFailure(
		supplyCostError.value,
		'The connection failed before the server confirmed the change. Check the supply cost before trying again.',
	).message;
});
function requestSupplyCostEdit(item: SupplyCostTarget) {
	supplyCostError.value = null;
	supplyCostValidationError.value = null;
	supplyCostInput.value =
		item.unitSupplyCost === null
			? ''
			: formatMoneyInput(item.unitSupplyCost);
	supplyCostTarget.value = item;
}
function closeSupplyCostModal() {
	if (pendingSupplyCostId.value !== null) return;
	supplyCostTarget.value = null;
	supplyCostValidationError.value = null;
}
async function saveSupplyCost() {
	const target = supplyCostTarget.value;
	if (!target || pendingSupplyCostId.value !== null) return;
	supplyCostError.value = null;
	supplyCostValidationError.value = null;
	const input = supplyCostInput.value.trim();
	const supplyCost = input === '' ? null : parseProductMoney(input);
	if (supplyCost === undefined) {
		supplyCostValidationError.value =
			'Enter a valid non-negative supply cost or leave it empty.';
		return;
	}
	pendingSupplyCostId.value = target.productId;
	try {
		await updateFormItemSupplyCost({
			formId: props.formId,
			productId: target.productId,
			supplyCost,
		});
		supplyCostTarget.value = null;
		toast.add({
			title: 'Supply cost updated',
			description:
				supplyCost === null
					? `Cleared the supply cost for ${target.productName}; preparation totals are incomplete until a cost is set.`
					: `Set ${target.productName} to ${formatCurrency(supplyCost)} each for this form.`,
			color: 'success',
		});
	} catch {
		// Keep the dialog open so the operator can retry; the error shows inline.
	} finally {
		pendingSupplyCostId.value = null;
	}
}

const formatDateTime = (timestamp: number) =>
	new Intl.DateTimeFormat('en', {
		dateStyle: 'medium',
		timeStyle: 'short',
		timeZone: 'Europe/Berlin',
	}).format(timestamp);

const SUBMISSIONS_PAGE_SIZE = 25;
const SUBMISSIONS_PAGE_TIMEOUT_MS = 20_000;
const SUBMISSIONS_PAGE_RETRIES = 2;
const exporting = ref<'totals' | 'orders' | null>(null);

// The orders export waits on paginated query updates, so it can be in flight
// when the panel closes or the operator selects another form. Cancellation
// rejects that wait instead of leaving its timeout to restart the retry loop.
type ExportCancellation = 'unmounted' | 'form-changed';
class ExportCancelledError extends Error {
	constructor(readonly reason: ExportCancellation) {
		super('Orders export cancelled');
	}
}
// Watchers started from the export button live outside the setup effect
// scope, so they are stopped explicitly when the panel unmounts.
const pendingStops = new Set<() => void>();
let cancelPendingPageWait: ((reason: ExportCancellation) => void) | null = null;
// The unmount hook may run between a page wait settling and the export
// continuing; `props.formId` does not change then, so track unmount itself.
let panelUnmounted = false;
onBeforeUnmount(() => {
	panelUnmounted = true;
	for (const stop of pendingStops) stop();
	pendingStops.clear();
	cancelPendingPageWait?.('unmounted');
});
// A form switch re-subscribes the paginated query; stop waiting on the old
// form immediately so its export cannot continue against the new pages.
watch(
	() => props.formId,
	() => cancelPendingPageWait?.('form-changed'),
);
const canExportTotals = computed(
	() =>
		!preparationPending.value &&
		!preparationError.value &&
		(preparationTotals.value?.length ?? 0) > 0,
);
const canExportOrders = computed(
	() =>
		!submissionsPending.value &&
		!submissionsError.value &&
		(submissions.value?.length ?? 0) > 0,
);

function downloadTotalsCsv() {
	if (exporting.value !== null || !canExportTotals.value) return;
	const totals = preparationTotals.value ?? [];
	exporting.value = 'totals';
	try {
		downloadCsv(
			buildPreorderTotalsCsv(totals),
			preorderCsvFilename(props.formName, 'totals'),
		);
	} finally {
		exporting.value = null;
	}
}

function submissionsSettled(previousCount: number) {
	return () =>
		submissionsDone.value ||
		submissionsError.value !== null ||
		(submissions.value?.length ?? 0) !== previousCount;
}

function waitForNextSubmissionsPage(previousCount: number) {
	return new Promise<void>((resolve, reject) => {
		const settled = submissionsSettled(previousCount);
		if (settled()) {
			resolve();
			return;
		}
		const timeout: { handle?: ReturnType<typeof setTimeout> } = {};
		function finish() {
			stop();
			pendingStops.delete(stop);
			if (timeout.handle) clearTimeout(timeout.handle);
			cancelPendingPageWait = null;
		}
		const stop = watch(
			[submissions, submissionsDone, submissionsError],
			() => {
				if (!settled()) return;
				finish();
				resolve();
			},
		);
		pendingStops.add(stop);
		cancelPendingPageWait = (reason) => {
			finish();
			reject(new ExportCancelledError(reason));
		};
		timeout.handle = setTimeout(() => {
			finish();
			reject(
				new Error(
					'Orders stopped loading before every submission was available.',
				),
			);
		}, SUBMISSIONS_PAGE_TIMEOUT_MS);
	});
}

async function loadAllSubmissions(expectedFormId: Id<'preorderForms'>) {
	let retries = 0;
	while (!submissionsDone.value) {
		if (panelUnmounted) throw new ExportCancelledError('unmounted');
		if (props.formId !== expectedFormId) {
			throw new ExportCancelledError('form-changed');
		}
		if (submissionsError.value) throw submissionsError.value;
		const before = submissions.value?.length ?? 0;
		const nextPage = waitForNextSubmissionsPage(before);
		// vue-convex returns false when the query is done, has an error, or a
		// page is already in flight; the awaited settle promise covers the
		// in-flight case, so the return value needs no separate handling.
		loadMoreSubmissions(SUBMISSIONS_PAGE_SIZE);
		try {
			await nextPage;
			retries = 0;
		} catch (error) {
			// Cancellation ends the export at once, even with retries left.
			if (error instanceof ExportCancelledError) throw error;
			// A page that stalls can be a transient subscription gap (for
			// example, an order removed mid-export changed the page size).
			// Retry a bounded number of times before giving up.
			if (retries >= SUBMISSIONS_PAGE_RETRIES) throw error;
			retries += 1;
		}
	}
	if (panelUnmounted) throw new ExportCancelledError('unmounted');
	if (props.formId !== expectedFormId) {
		throw new ExportCancelledError('form-changed');
	}
	if (submissionsError.value) throw submissionsError.value;
}

async function downloadOrdersCsv() {
	if (exporting.value !== null || !canExportOrders.value) return;
	exporting.value = 'orders';
	// Pin the export to the form it started on: selecting another form while
	// the pages load must not write this form's orders into a file.
	const exportFormId = props.formId;
	try {
		// Export the complete form, not just the pages already rendered.
		await loadAllSubmissions(exportFormId);
		if (panelUnmounted) throw new ExportCancelledError('unmounted');
		if (props.formId !== exportFormId) {
			throw new ExportCancelledError('form-changed');
		}
		const { csv, rowCount } = buildPreorderOrdersCsv(
			submissions.value ?? [],
		);
		if (rowCount === 0) {
			toast.add({
				title: 'No ordered items to export',
				description:
					'This form has no submitted order lines. Preparation totals export is still available.',
				color: 'error',
			});
			return;
		}
		downloadCsv(csv, preorderCsvFilename(props.formName, 'orders'));
	} catch (error) {
		if (error instanceof ExportCancelledError) {
			// Closing the panel needs no feedback. A form switch does: the
			// operator never got a file and must retry on the current form.
			if (error.reason === 'form-changed') {
				toast.add({
					title: 'Orders export cancelled',
					description:
						'The selected form changed before the export finished. Start the export again for the current form.',
					color: 'warning',
				});
			}
			return;
		}
		toast.add({
			title: 'Could not export orders',
			description: describeMutationFailure(
				error,
				'Orders could not be exported. Please try again.',
			).message,
			color: 'error',
		});
	} finally {
		exporting.value = null;
	}
}
</script>
