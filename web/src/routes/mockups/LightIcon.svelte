<script lang="ts">
	import type { Light } from './mock.ts';

	let { light, class: cls = 'size-6' }: { light: Light; class?: string } = $props();
</script>

<!-- Check: leave it. Clock: not yet. Exclamation: now. Shape carries the meaning, not only colour. -->
<svg
	aria-hidden="true"
	class={cls}
	viewBox="0 0 24 24"
	fill="none"
	stroke="currentColor"
	stroke-width="2.5"
	stroke-linecap="round"
	stroke-linejoin="round"
>
	{#if light === 'green'}
		<path d="M5 12.5l4.5 4.5L19 7.5" />
	{:else if light === 'amber'}
		<circle cx="12" cy="12" r="9" />
		<path d="M12 7v5l3 2" />
	{:else}
		<path d="M12 4v10" />
		<path d="M12 19.5v.5" />
	{/if}
</svg>
