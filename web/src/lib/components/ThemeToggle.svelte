<script lang="ts">
	import { onMount } from 'svelte';

	type Theme = 'light' | 'dark';
	const KEY = 'shovelormelt:theme';
	// Browser chrome colour per theme; app.html applies the stored choice before first paint.
	const THEME_COLOR: Record<Theme, string> = { light: '#ffffff', dark: '#1d232a' };

	let theme = $state<Theme>('light');

	onMount(() => {
		const set = document.documentElement.dataset.theme;
		if (set === 'light' || set === 'dark') theme = set;
		else theme = matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
	});

	function toggle() {
		theme = theme === 'dark' ? 'light' : 'dark';
		document.documentElement.dataset.theme = theme;
		for (const meta of document.querySelectorAll('meta[name="theme-color"]')) {
			meta.setAttribute('content', THEME_COLOR[theme]);
		}
		try {
			localStorage.setItem(KEY, theme);
		} catch {
			// Storage disabled: the choice lasts for this page only.
		}
	}
</script>

<button
	type="button"
	class="btn btn-ghost btn-circle"
	aria-label={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
	onclick={toggle}
>
	{#if theme === 'dark'}
		<svg
			aria-hidden="true"
			class="h-6 w-6"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="2"
			stroke-linecap="round"
		>
			<circle cx="12" cy="12" r="4" />
			<path
				d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41"
			/>
		</svg>
	{:else}
		<svg
			aria-hidden="true"
			class="h-6 w-6"
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="2"
			stroke-linecap="round"
			stroke-linejoin="round"
		>
			<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
		</svg>
	{/if}
</button>
