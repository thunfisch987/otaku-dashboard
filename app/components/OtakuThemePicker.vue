<template>
	<UPopover
		v-if="!isPhone"
		v-model:open="open"
		:content="{
			side: 'bottom',
			align: 'end',
			sideOffset: 10,
			collisionPadding: 12,
		}"
		:ui="{
			content:
				'max-h-[calc(100dvh-6rem)] w-[22rem] max-w-[calc(100vw-1.5rem)] overflow-y-auto p-3',
		}"
	>
		<UButton v-bind="triggerProps" />
		<template #content>
			<OtakuThemePanel />
		</template>
	</UPopover>

	<template v-else>
		<UButton
			v-bind="triggerProps"
			aria-haspopup="dialog"
			:aria-expanded="open"
			@click="open = true"
		/>
		<UDrawer
			v-model:open="open"
			title="Appearance"
			:close="{
				size: 'lg',
				class: 'size-11 shrink-0 justify-center p-0',
			}"
			:ui="{
				content: 'rounded-t-2xl',
				container: 'gap-3 p-0',
				header: 'px-4 pt-2 pb-0',
				body: 'px-4 pb-[max(1rem,env(safe-area-inset-bottom))]',
			}"
		>
			<template #body>
				<OtakuThemePanel />
			</template>
		</UDrawer>
	</template>
</template>

<script setup lang="ts">
const open = ref(false);
const isPhone = ref(false);
let phoneQuery: MediaQueryList | undefined;

const updateIsPhone = () => {
	isPhone.value = phoneQuery?.matches ?? false;
};

onMounted(() => {
	phoneQuery = window.matchMedia('(max-width: 639px)');
	updateIsPhone();
	phoneQuery.addEventListener('change', updateIsPhone);
});

onBeforeUnmount(() => {
	phoneQuery?.removeEventListener('change', updateIsPhone);
});

const triggerProps = {
	color: 'neutral' as const,
	variant: 'ghost' as const,
	icon: 'i-lucide-palette',
	'aria-label': 'Choose theme',
	title: 'Theme',
	size: 'lg' as const,
	class: 'size-11 shrink-0 justify-center p-0',
	ui: { leadingIcon: 'text-primary' },
};
</script>
