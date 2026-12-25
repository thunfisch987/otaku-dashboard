<template>
	<UPopover
		:ui="{ content: 'w-80 max-w-[calc(100vw-2rem)] p-2' }"
		placement="bottom-end"
	>
		<UButton
			color="neutral"
			variant="ghost"
			icon="i-lucide-palette"
			aria-label="Choose theme"
			title="Theme"
		/>
		<template #content="{ close }">
			<div
				class="flex flex-col gap-0.5"
				role="group"
				aria-label="Theme"
			>
				<p
					class="px-2 pt-1 pb-1.5 text-xs font-semibold tracking-wide text-muted uppercase"
				>
					Theme
				</p>
				<button
					v-for="option in themes"
					:key="option.id"
					type="button"
					role="menuitemradio"
					:aria-checked="theme === option.id"
					class="flex w-full cursor-pointer items-start gap-3 rounded-md px-2 py-2 text-left hover:bg-elevated focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-primary"
					:class="theme === option.id ? 'bg-elevated' : ''"
					@click="selectTheme(option.id, close)"
				>
					<span
						class="mt-0.5 flex shrink-0 overflow-hidden rounded-full border border-default"
						aria-hidden="true"
					>
						<span
							v-for="swatch in option.swatches"
							:key="swatch"
							class="size-2.5"
							:style="{ backgroundColor: swatch }"
						/>
					</span>
					<span class="flex min-w-0 flex-col gap-0.5">
						<span class="text-sm font-medium text-highlighted">
							{{ option.label }}
						</span>
						<span class="text-xs leading-snug text-muted">
							{{ option.description }}
						</span>
					</span>
					<UIcon
						v-if="theme === option.id"
						name="i-lucide-check"
						class="mt-0.5 ml-auto size-4 shrink-0 text-primary"
					/>
				</button>
			</div>
		</template>
	</UPopover>
</template>

<script setup lang="ts">
import type { ThemeId } from '~/utils/themes';

const { theme, setTheme, themes } = useTheme();

function selectTheme(id: ThemeId, close: () => void) {
	setTheme(id);
	close();
}
</script>
