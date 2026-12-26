<template>
	<div class="flex flex-col gap-4">
		<section>
			<h2
				:id="themeHeadingId"
				class="mb-2.5 text-sm font-semibold text-highlighted"
			>
				Theme
			</h2>
			<div
				class="grid grid-cols-2 gap-2"
				role="radiogroup"
				:aria-labelledby="themeHeadingId"
			>
				<button
					v-for="(option, index) in themes"
					:key="option.id"
					type="button"
					role="radio"
					:aria-checked="theme === option.id"
					:tabindex="theme === option.id ? 0 : -1"
					class="group flex cursor-pointer flex-col overflow-hidden rounded-lg border bg-default text-left transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
					:class="
						theme === option.id
							? 'border-primary ring-2 ring-primary'
							: 'border-default hover:border-accented hover:bg-elevated'
					"
					@click="selectTheme(option.id)"
					@keydown="onThemeKeydown($event, index, themes.length)"
				>
					<span
						class="flex h-8 w-full shrink-0"
						aria-hidden="true"
					>
						<span
							v-for="(swatch, swatchIndex) in option.swatches"
							:key="swatch"
							class="flex-1"
							:style="{
								backgroundColor: themeSwatch(
									option,
									swatch,
									swatchIndex,
								),
							}"
						/>
					</span>
					<span class="flex flex-1 items-start gap-2 p-2.5">
						<span class="flex min-w-0 flex-1 flex-col gap-0.5">
							<span
								class="text-sm leading-tight font-semibold text-highlighted"
							>
								{{ option.label }}
							</span>
							<span class="text-xs leading-snug text-muted">
								{{ themeDescription(option) }}
							</span>
						</span>
						<span
							v-if="theme === option.id"
							class="mt-0.5 flex size-5 shrink-0 items-center justify-center rounded-full bg-primary text-inverted"
							aria-hidden="true"
						>
							<UIcon
								name="i-lucide-check"
								class="size-3.5"
							/>
						</span>
					</span>
				</button>
			</div>
		</section>

		<section
			v-if="theme === 'nuxt'"
			class="border-t border-muted pt-4"
			:aria-labelledby="primaryHeadingId"
		>
			<div class="mb-3 flex items-start justify-between gap-3">
				<div class="min-w-0">
					<h2
						:id="primaryHeadingId"
						class="text-sm font-semibold text-highlighted"
					>
						Primary color
					</h2>
					<p class="mt-0.5 text-xs text-muted">
						Used for buttons, links, and highlights.
					</p>
				</div>
				<span
					class="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-elevated px-2.5 py-1 text-xs font-medium text-toned"
				>
					<span
						class="size-2.5 rounded-full"
						:style="{
							background: `linear-gradient(135deg, var(--color-${primaryColor}-400), var(--color-${primaryColor}-500), var(--color-${primaryColor}-600))`,
						}"
						aria-hidden="true"
					/>
					{{ activePrimary?.label }}
				</span>
			</div>
			<div
				class="grid grid-cols-6 gap-1.5"
				role="radiogroup"
				:aria-labelledby="primaryHeadingId"
			>
				<button
					v-for="(color, index) in primaryColors"
					:key="color.id"
					type="button"
					role="radio"
					:aria-checked="primaryColor === color.id"
					:aria-label="color.label"
					:title="color.label"
					:tabindex="primaryColor === color.id ? 0 : -1"
					class="relative flex aspect-square min-h-11 w-full cursor-pointer items-center justify-center rounded-xl p-1.5 transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
					:class="
						primaryColor === color.id
							? 'bg-elevated ring-2 ring-primary'
							: 'hover:bg-elevated'
					"
					@click="selectPrimary(color.id)"
					@keydown="
						onPrimaryKeydown($event, index, primaryColors.length)
					"
				>
					<span
						class="size-full rounded-full border border-black/10 dark:border-white/15"
						:style="{
							background: `linear-gradient(135deg, var(--color-${color.id}-400), var(--color-${color.id}-500), var(--color-${color.id}-600))`,
						}"
						aria-hidden="true"
					/>
					<span
						v-if="primaryColor === color.id"
						class="absolute flex size-5 items-center justify-center rounded-full bg-black/45 text-white ring-1 ring-white/70"
						aria-hidden="true"
					>
						<UIcon
							name="i-lucide-check"
							class="size-3.5"
						/>
					</span>
				</button>
			</div>
		</section>
	</div>
</template>

<script setup lang="ts">
import type { PrimaryColorId, ThemeId, ThemeOption } from '~/utils/themes';

const {
	theme,
	setTheme,
	themes,
	primaryColor,
	setPrimaryColor,
	primaryColors,
} = useTheme();

const themeHeadingId = useId();
const primaryHeadingId = useId();

const activePrimary = computed(() =>
	primaryColors.find((color) => color.id === primaryColor.value),
);

function themeDescription(option: ThemeOption) {
	return option.id === 'nuxt'
		? 'Clean slate surfaces and system fonts, with any primary color.'
		: option.description;
}

function themeSwatch(option: ThemeOption, swatch: string, index: number) {
	return option.id === 'nuxt' && index === 1
		? `var(--color-${primaryColor.value}-600)`
		: swatch;
}

function onThemeKeydown(event: KeyboardEvent, index: number, count: number) {
	moveRadio(event, index, count, (next) => {
		const option = themes[next];
		if (option) selectTheme(option.id);
	});
}

function onPrimaryKeydown(event: KeyboardEvent, index: number, count: number) {
	moveRadio(event, index, count, (next) => {
		const color = primaryColors[next];
		if (color) selectPrimary(color.id);
	});
}

function moveRadio(
	event: KeyboardEvent,
	index: number,
	count: number,
	select: (index: number) => void,
) {
	let next: number | undefined;
	switch (event.key) {
		case 'ArrowRight':
		case 'ArrowDown':
			next = (index + 1) % count;
			break;
		case 'ArrowLeft':
		case 'ArrowUp':
			next = (index - 1 + count) % count;
			break;
		case 'Home':
			next = 0;
			break;
		case 'End':
			next = count - 1;
			break;
		default:
			return;
	}

	event.preventDefault();
	const group = (event.currentTarget as HTMLElement | null)?.closest(
		'[role="radiogroup"]',
	);
	const options =
		group?.querySelectorAll<HTMLButtonElement>('[role="radio"]');
	options?.[next]?.focus();
	select(next);
}

function selectTheme(id: ThemeId) {
	setTheme(id);
}

function selectPrimary(id: PrimaryColorId) {
	setPrimaryColor(id);
}
</script>
