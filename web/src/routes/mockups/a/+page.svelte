<script lang="ts">
	import DetailsBody from '../DetailsBody.svelte';
	import LightIcon from '../LightIcon.svelte';
	import Shell from '../Shell.svelte';

	// Literal class strings so Tailwind picks them up.
	const DOT = {
		green: 'bg-success text-success-content',
		amber: 'bg-warning text-warning-content',
		red: 'bg-error text-error-content'
	};
</script>

<!-- A · One answer: just the answer and why, centred, on a calm page. Everything else folds. -->
<Shell name="A · One answer">
	{#snippet children(s)}
		<article class="mx-auto flex max-w-xl flex-col items-center gap-8 py-6 text-center sm:py-16">
			<div class="flex flex-col items-center gap-4" aria-live="polite" aria-atomic="true">
				<span class="grid size-14 place-items-center rounded-full {DOT[s.light]}">
					<LightIcon light={s.light} class="size-8" />
				</span>
				<h1 class="text-5xl leading-tight font-black text-balance sm:text-6xl">{s.answer}</h1>
				{#if s.when}
					<p class="text-xl font-semibold">{s.when}</p>
				{/if}
				<p class="max-w-md text-lg text-pretty text-base-content/80">{s.why}</p>
			</div>

			<details class="collapse-arrow collapse w-full bg-base-100 text-left shadow-sm">
				<summary class="collapse-title font-semibold">Details</summary>
				<div class="collapse-content">
					<DetailsBody {s} />
				</div>
			</details>
		</article>
	{/snippet}
</Shell>
