import type { PatchProductSchema, ProductSchema } from './types';
import type { Row } from '@tanstack/vue-table';
import { formatMoneyInput } from '~/utils/currency';

export function applyProductToEditForm(product: ProductSchema) {
	const editProductState = useState<PatchProductSchema>('editProductState');
	const editProductOriginalAmount = useState<number>(
		'editProductOriginalAmount',
		() => 0,
	);
	const editProductOriginalCategory = useState<
		PatchProductSchema['category']
	>('editProductOriginalCategory', () => 'other');

	editProductOriginalAmount.value = product.amount;
	editProductOriginalCategory.value = product.category;
	editProductState.value.amount = product.amount;
	editProductState.value.picture = product.picture;
	editProductState.value.helperPrice =
		product.helperPrice === undefined
			? ''
			: formatMoneyInput(product.helperPrice);
	editProductState.value.supplyCost =
		product.supplyCost === undefined
			? ''
			: formatMoneyInput(product.supplyCost);
	editProductState.value.price = formatMoneyInput(product.price);
	editProductState.value.productname = product.productname;
	editProductState.value.category = product.category;
	editProductState.value.supplier = product.supplier;
	editProductState.value._id = String(product._id);
	editProductState.value.updatedAt = product.updatedAt;
}

export function prepareEditForm(row: Row<ProductSchema>) {
	const editProductOpen = useState<boolean>('editProductOpen');
	editProductOpen.value = true;
	applyProductToEditForm(row.original);
}

export function rebaseEditFormOnLiveProduct(product: ProductSchema): boolean {
	const editProductState = useState<PatchProductSchema>('editProductState');
	const editProductOriginalAmount = useState<number>(
		'editProductOriginalAmount',
		() => 0,
	);
	if (
		product.updatedAt === editProductState.value.updatedAt &&
		product.amount === editProductOriginalAmount.value
	) {
		return false;
	}
	applyProductToEditForm(product);
	return true;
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
