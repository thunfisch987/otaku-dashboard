<template>
	<div class="mx-auto max-w-7xl space-y-6 px-4 py-6 sm:px-6 lg:px-8">
		<div
			class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between"
		>
			<div>
				<h1 class="text-3xl font-semibold">Sales records</h1>
				<p class="mt-2 text-muted">
					Review completed sales and download a daily reconciliation
					CSV.
				</p>
			</div>
			<div class="flex flex-col gap-3 sm:flex-row sm:items-end">
				<label
					class="flex flex-col gap-1 font-medium"
					for="sales-day"
				>
					Select day
					<UInput
						id="sales-day"
						v-model="selectedDay"
						type="date"
						class="min-h-12"
					/>
				</label>
				<UButton
					class="min-h-12 justify-center"
					icon="i-lucide-download"
					:loading="exporting"
					:disabled="
						exporting ||
						isLoading ||
						!convexAuthenticated ||
						!!salesError ||
						!dayRange ||
						!isDone ||
						saleRows.length === 0
					"
					@click="downloadCsv"
				>
					Download CSV
				</UButton>
			</div>
		</div>

		<div
			v-if="isLoading"
			class="rounded-lg border p-6 text-center"
		>
			Loading sales records…
		</div>
		<UAlert
			v-else-if="!convexAuthenticated"
			title="You are not connected to sales records"
			description="Sign in again to load daily sales records."
			color="error"
			icon="i-lucide-circle-alert"
		/>
		<UAlert
			v-else-if="!dayRange"
			title="Choose a valid day"
			description="Enter a complete date to load sales records for that day."
			color="warning"
			icon="i-lucide-calendar-x"
		/>
		<div
			v-else-if="salesError && sales.length === 0"
			class="space-y-2"
		>
			<UAlert
				title="Sales records could not be loaded"
				description="Check your connection and retry loading the day."
				color="error"
				icon="i-lucide-circle-alert"
			/>
			<UButton
				variant="outline"
				icon="i-lucide-refresh-cw"
				:disabled="salesPending"
				@click="resetSalesQuery"
				>Retry loading sales</UButton
			>
		</div>
		<div
			v-else-if="sales.length === 0 && isDone"
			class="rounded-lg border p-6 text-center text-muted"
		>
			No sales recorded for {{ selectedDay }}.
		</div>
		<template v-else>
			<div
				v-if="salesError"
				class="space-y-2"
			>
				<UAlert
					title="Additional sales could not be loaded"
					description="Sales already loaded are kept, but the totals are incomplete. Retry to reload the day."
					color="error"
					icon="i-lucide-circle-alert"
				/>
				<UButton
					variant="outline"
					icon="i-lucide-refresh-cw"
					:disabled="salesPending"
					@click="resetSalesQuery"
					>Retry loading sales</UButton
				>
			</div>
			<div
				v-if="!isDone && !salesError"
				class="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-4"
				role="status"
			>
				<p>
					{{ sales.length }} sales loaded so far. Totals are partial;
					load all records before downloading.
				</p>
				<UButton
					class="min-h-11"
					:loading="isLoadingMore"
					:disabled="isLoadingMore"
					@click="loadMore(100)"
				>
					Load more sales
				</UButton>
			</div>
			<div
				v-if="sales.length > 0"
				class="space-y-4"
			>
				<div
					class="flex flex-wrap gap-x-8 gap-y-2 rounded-lg border p-4"
				>
					<p>
						<span class="font-medium">
							{{
								salesComplete
									? 'Sales:'
									: 'Sales loaded so far:'
							}}
						</span>
						{{ sales.length }}
					</p>
					<p>
						<span class="font-medium">
							{{
								salesComplete
									? 'Items sold:'
									: 'Items sold loaded so far:'
							}}
						</span>
						{{ totalQuantity }}
					</p>
					<p>
						<span class="font-medium">
							{{
								salesComplete
									? 'Total:'
									: 'Total loaded so far:'
							}}
						</span>
						{{ formatCurrency(totalSales) }}
					</p>
				</div>
				<div
					class="max-w-full overflow-x-auto rounded-lg border max-md:hidden"
				>
					<UTable
						:data="saleRows"
						:columns="saleColumns"
						class="min-w-[60rem]"
					/>
				</div>
				<TransactionsSaleList
					:sales="sales"
					:is-reverting="isReverting"
					class="md:hidden"
					@revert="askRevertSale"
				/>
			</div>
		</template>

		<UModal
			v-model:open="revertOpen"
			title="Revert sale"
			:description="revertDescription"
			:ui="{ footer: 'justify-end' }"
		>
			<template #footer>
				<div class="flex flex-wrap justify-end gap-2">
					<UButton
						color="neutral"
						label="Cancel"
						:disabled="isReverting"
						@click="revertOpen = false"
					/>
					<UButton
						label="Revert sale"
						icon="i-lucide-rotate-ccw"
						color="error"
						:loading="isReverting"
						:disabled="isReverting"
						@click="confirmRevert"
					/>
				</div>
				<UAlert
					v-if="revertError"
					title="Could not revert the sale"
					:description="revertErrorMessage"
					class="mt-3"
					color="error"
					icon="i-lucide-circle-alert"
				/>
			</template>
		</UModal>
	</div>
</template>

<script setup lang="ts">
import { api } from '#convex/api';
import { UButton } from '#components';
import type { TableColumn } from '@nuxt/ui';
import { h } from 'vue';
import type { Id } from '~~/convex/_generated/dataModel';
import type { SaleWithItems } from '~/components/Transactions/types';
import {
	businessDateKey,
	businessDayRange,
	formatBusinessTime,
} from '~/utils/businessTime';
import { formatCurrency } from '~/utils/currency';
import { describeMutationFailure } from '~/utils/mutationOutcome';
import {
	buildSalesCsv,
	downloadCsv as saveCsvFile,
	formatDateInput,
	salesCsvFilename,
	type SalesCsvRow,
} from '~/utils/csv';

const { isLoading: convexAuthLoading, isAuthenticated: convexAuthenticated } =
	useAppConvexAuth();
const selectedDay = ref(businessDateKey());
const dayRange = computed(() => businessDayRange(selectedDay.value));
const salesQueryArgs = computed(() =>
	convexAuthLoading.value || !convexAuthenticated.value || !dayRange.value
		? 'skip'
		: dayRange.value,
);
const {
	data: salesData,
	isPending: salesPending,
	error: salesError,
	isDone,
	isLoadingMore,
	loadMore,
	reset: resetSalesQuery,
} = useConvexPaginatedQuery(api.transactions.listSalesForDay, salesQueryArgs, {
	numItems: 100,
});
const isLoading = computed(() => convexAuthLoading.value || salesPending.value);
const sales = computed(() => (salesData.value ?? []) as SaleWithItems[]);
const salesComplete = computed(() => isDone.value && !salesError.value);
type SaleRow = SalesCsvRow & {
	_saleId: Id<'sales'>;
	_isFirstRow: boolean;
};

const saleRows = computed<SaleRow[]>(() =>
	sales.value.flatMap((sale) => {
		const time = formatBusinessTime(sale.timestamp);
		const saleTotal = formatCurrency(sale.total);
		return sale.items.map((item, itemIndex) => ({
			Time: time,
			'Sale ID': sale._id,
			Operator: sale.operatorName,
			Helper: itemIndex === 0 ? (sale.isHelper ? 'Yes' : 'No') : '',
			Product: item.productName,
			Quantity: item.quantity,
			'Unit price': formatCurrency(item.unitPrice),
			'Line total': formatCurrency(item.lineTotal),
			'Sale total': itemIndex === 0 ? saleTotal : '',
			_saleId: sale._id as Id<'sales'>,
			_isFirstRow: itemIndex === 0,
		}));
	}),
);

const {
	mutate: revertSale,
	isPending: isReverting,
	error: revertError,
} = useConvexMutation(api.transactions.revertSale);
const revertSaleId = ref<Id<'sales'> | null>(null);
const revertOpen = ref(false);
const revertSaleTotal = computed(() =>
	formatCurrency(
		sales.value.find((sale) => sale._id === revertSaleId.value)?.total ?? 0,
	),
);
const revertSaleRecord = computed(() =>
	sales.value.find((sale) => sale._id === revertSaleId.value),
);
const revertDescription = computed(() =>
	revertSaleRecord.value
		? `This will delete sale ${revertSaleId.value} (${revertSaleTotal.value}), remove its items, and restore this stock to inventory: ${revertSaleRecord.value.items.map((item) => `${item.productName} × ${item.quantity}`).join(', ')}.`
		: '',
);
const revertErrorMessage = computed(() => {
	if (!revertError.value) return '';
	return describeMutationFailure(
		revertError.value,
		'The connection failed before the server confirmed the revert. Reload the sales list before trying again.',
	).message;
});

function askRevertSale(saleId: string) {
	revertSaleId.value = saleId as Id<'sales'>;
	revertOpen.value = true;
}

async function confirmRevert() {
	if (!revertSaleId.value || isReverting.value) return;
	try {
		await revertSale({ saleId: revertSaleId.value });
		revertOpen.value = false;
		revertSaleId.value = null;
	} catch {
		// Keep the confirmation open so the operator can retry.
	}
}

const saleColumns: TableColumn<SaleRow>[] = [
	{
		accessorKey: 'Time',
		header: 'Time',
	},
	{
		accessorKey: 'Sale ID',
		header: 'Sale ID',
	},
	{
		accessorKey: 'Operator',
		header: 'Operator',
	},
	{
		accessorKey: 'Helper',
		header: 'Helper',
	},
	{
		accessorKey: 'Product',
		header: 'Product',
	},
	{
		accessorKey: 'Quantity',
		header: 'Quantity',
	},
	{
		accessorKey: 'Unit price',
		header: 'Unit price',
	},
	{
		accessorKey: 'Line total',
		header: 'Line total',
	},
	{
		accessorKey: 'Sale total',
		header: 'Sale total',
	},
	{
		id: 'revert',
		header: '',
		cell: ({ row }) => {
			const original = row.original as SaleRow;
			if (!original._isFirstRow) return '';
			return h(UButton, {
				label: 'Revert',
				icon: 'i-lucide-rotate-ccw',
				color: 'error',
				variant: 'subtle',
				size: 'sm',
				class: 'min-h-11',
				disabled: isReverting.value,
				'aria-label': `Revert sale ${original._saleId}`,
				onClick: () => askRevertSale(original._saleId),
			});
		},
	},
];
const totalQuantity = computed(() =>
	sales.value.reduce(
		(total, sale) =>
			total +
			sale.items.reduce(
				(saleTotal, item) => saleTotal + item.quantity,
				0,
			),
		0,
	),
);
const totalSales = computed(() =>
	sales.value.reduce((total, sale) => total + sale.total, 0),
);

const exporting = ref(false);
const toast = useToast();

async function downloadCsv() {
	const exportDay = selectedDay.value;
	// The query is skipped for an empty or invalid date. Guard here as well as
	// in the button so retained rows from the previous query cannot be exported.
	if (
		!convexAuthenticated.value ||
		!dayRange.value ||
		isLoading.value ||
		salesError.value ||
		!isDone.value
	) {
		return;
	}
	if (exporting.value) return;
	exporting.value = true;
	try {
		// Let the loading state render before building the CSV synchronously.
		await nextTick();
		await new Promise<void>((resolve) => {
			const timeout = setTimeout(resolve, 100);
			requestAnimationFrame(() =>
				requestAnimationFrame(() => {
					clearTimeout(timeout);
					resolve();
				}),
			);
		});
		// The day input stays editable during the yield; never label another
		// day's rows, or an incomplete query, as this export.
		if (
			!convexAuthenticated.value ||
			selectedDay.value !== exportDay ||
			!dayRange.value ||
			isLoading.value ||
			!isDone.value
		) {
			toast.add({
				title: 'Sales export cancelled',
				description:
					selectedDay.value !== exportDay
						? 'The selected day changed before the export finished. Start the export again for the current day.'
						: 'Sales records changed while the export was preparing. Try again.',
				color: 'warning',
			});
			return;
		}
		saveCsvFile(buildSalesCsv(saleRows.value), salesCsvFilename(exportDay));
	} catch (error) {
		toast.add({
			title: 'Could not export sales',
			description:
				error instanceof Error ? error.message : 'Please try again.',
			color: 'error',
		});
	} finally {
		exporting.value = false;
	}
}
</script>
