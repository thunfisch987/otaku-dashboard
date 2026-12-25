<template>
	<NuxtRouteAnnouncer />
	<NuxtPwaManifest />
	<UApp>
		<NuxtLoadingIndicator color="var(--ui-primary)" />
		<NuxtLayout>
			<NuxtPage />
		</NuxtLayout>
	</UApp>
</template>

<script setup lang="ts">
const { theme } = useTheme();

useHead({
	htmlAttrs: {
		'data-theme': () => theme.value,
	},
});
</script>
