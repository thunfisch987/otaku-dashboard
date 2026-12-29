import type { PatchProductSchema, ProductSchema } from './types';
import type { Row } from '@tanstack/vue-table';
import { formatMoneyInput } from '~/utils/currency';

export function prepareEditForm(row: Row<ProductSchema>) {
	const editProductState = useState<PatchProductSchema>('editProductState');
	const editProductOpen = useState<boolean>('editProductOpen');
	const editProductOriginalAmount = useState<number>(
		'editProductOriginalAmount',
		() => 0,
	);
	const editProductOriginalCategory = useState<
		PatchProductSchema['category']
	>('editProductOriginalCategory', () => 'other');

	editProductOriginalAmount.value = row.original.amount;
	editProductOriginalCategory.value = row.original.category;
	editProductOpen.value = true;
	editProductState.value.amount = row.original.amount;
	editProductState.value.picture = row.original.picture;
	editProductState.value.helperPrice =
		row.original.helperPrice === undefined
			? ''
			: formatMoneyInput(row.original.helperPrice);
	editProductState.value.supplyCost =
		row.original.supplyCost === undefined
			? ''
			: formatMoneyInput(row.original.supplyCost);
	editProductState.value.price = formatMoneyInput(row.original.price);
	editProductState.value.productname = row.original.productname;
	editProductState.value.category = row.original.category;
	editProductState.value.supplier = row.original.supplier;
	editProductState.value._id = String(row.original._id);
	editProductState.value.updatedAt = row.original.updatedAt;
}

export function resetFormState() {
	const editProductState = useState<PatchProductSchema>('editProductState');
	const editProductOriginalAmount = useState<number>(
		'editProductOriginalAmount',
		() => 0,
	);
	const editProductOriginalCategory = useState<
		PatchProductSchema['category']
	>('editProductOriginalCategory', () => 'other');
	editProductOriginalAmount.value = 0;
	editProductOriginalCategory.value = 'other';
	editProductState.value.productname = '';
	editProductState.value.price = '';
	editProductState.value.category = 'other';
	editProductState.value.supplier = 'Otaku';
	editProductState.value.amount = 0;
	editProductState.value.picture = '';
	editProductState.value.helperPrice = '';
	editProductState.value.supplyCost = '';
	editProductState.value._id = '';
	editProductState.value.updatedAt = 0;
}
