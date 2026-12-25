<template>
	<NuxtRouteAnnouncer />
	<NuxtPwaManifest />
	<UApp>
		<NuxtLoadingIndicator color="var(--ui-primary)" />
		<UTheme :ui="themeUi">
			<NuxtLayout>
				<NuxtPage />
			</NuxtLayout>
		</UTheme>
	</UApp>
</template>

<script setup lang="ts">
import { getThemeUi } from '~/utils/themeUi';

const { theme, primaryColor } = useTheme();
const themeUi = computed(() => getThemeUi(theme.value));

useHead({
	htmlAttrs: {
		'data-theme': () => theme.value,
		'data-primary': () => primaryColor.value,
	},
});
</script>
