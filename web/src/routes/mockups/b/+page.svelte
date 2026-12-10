<script lang="ts">
	import DetailsBody from '../DetailsBody.svelte';
	import Shell from '../Shell.svelte';
</script>

<!-- B · Timeline: the answer, then the next day as 4 plain steps; the "why" is the sequence. -->
<Shell name="B · Timeline">
	{#snippet children(s)}
		<article class="flex flex-col gap-6">
			<div class="space-y-2" aria-live="polite" aria-atomic="true">
				<h1 class="text-4xl font-black text-balance sm:text-5xl">{s.answer}</h1>
				{#if s.when}
					<p class="text-lg font-semibold">{s.when}</p>
				{/if}
				<p class="text-base text-pretty text-base-content/80">{s.why}</p>
			</div>

			<section class="card bg-base-100 shadow-sm" aria-labelledby="b-steps">
				<div class="card-body gap-4 p-4 sm:p-6">
					<h2 id="b-steps" class="text-sm font-semibold text-base-content/80">What happens</h2>
					<!-- Down the page on a phone, across it on a wide screen. -->
					<ol class="grid gap-0 lg:grid-cols-4 lg:gap-4">
						{#each s.steps as step, i (i)}
							{@const last = i === s.steps.length - 1}
							<li class="grid grid-cols-[3.5rem_1rem_1fr] gap-x-3 lg:flex lg:flex-col lg:gap-2">
								<span class="pt-2 text-right text-sm font-semibold lg:pt-0 lg:text-left">
									{step.time}
								</span>
								<!-- The rail: a dot, and a line on to the next step. -->
								<span
									class="relative flex justify-center lg:h-4 lg:justify-start"
									aria-hidden="true"
								>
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
									class="mb-3 rounded-box px-3 py-2 lg:mb-0 {step.action
										? 'bg-primary font-semibold text-primary-content'
										: 'bg-base-200'}"
								>
									{#if step.action}<span class="sr-only">Your step: </span>{/if}{step.text}
								</p>
							</li>
						{/each}
					</ol>
				</div>
			</section>

			<details class="collapse-arrow collapse bg-base-100 shadow-sm">
				<summary class="collapse-title font-semibold">Details</summary>
				<div class="collapse-content">
					<DetailsBody {s} plan={false} />
				</div>
			</details>
		</article>
	{/snippet}
</Shell>
