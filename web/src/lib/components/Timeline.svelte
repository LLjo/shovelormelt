<script lang="ts">
	import type { Step } from '#lib/timeline.ts';

	let { steps }: { steps: Step[] } = $props();
</script>

<!-- Down the page on a phone, across it on a wide screen. -->
<ol class="grid gap-0 lg:auto-cols-fr lg:grid-flow-col lg:gap-4">
	{#each steps as step, i (i)}
		{@const last = i === steps.length - 1}
		<li class="grid grid-cols-[4.5rem_1rem_1fr] gap-x-3 lg:flex lg:flex-col lg:gap-2">
			<span class="pt-2 text-right text-sm font-semibold lg:pt-0 lg:text-left">
				{#if step.day}
					<span class="block text-xs font-normal text-base-content/80 lg:inline lg:text-sm">
						{step.day}
					</span>
				{/if}
				{step.time}
			</span>
			<!-- The rail: a dot, and a line on to the next step. -->
			<span class="relative flex justify-center lg:h-4 lg:justify-start" aria-hidden="true">
				<span
					class="z-10 mt-3 size-3 rounded-full lg:mt-0.5 {step.action
						? 'bg-primary ring-4 ring-primary/30'
						: 'bg-base-content/40'}"
				></span>
				{#if !last}
					<span
						class="absolute top-3 bottom-0 left-1/2 w-0.5 -translate-x-1/2 bg-base-300 lg:top-2 lg:right-[-1rem] lg:bottom-auto lg:left-3 lg:h-0.5 lg:w-auto lg:translate-x-0"
					></span>
				{/if}
			</span>
			<p
				class="mb-3 rounded-box px-3 py-2 text-pretty lg:mb-0 {step.action
					? 'bg-(--step-action) font-semibold text-primary-content'
					: 'bg-base-200'}"
			>
				{#if step.action}<span class="sr-only">Your step: </span>{/if}{step.text}
			</p>
		</li>
	{/each}
</ol>
