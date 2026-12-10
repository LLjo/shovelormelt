<script lang="ts">
	import type { Light } from '../mock.ts';
	import DetailsBody from '../DetailsBody.svelte';
	import LightIcon from '../LightIcon.svelte';
	import Shell from '../Shell.svelte';

	// Literal class strings so Tailwind picks them up.
	const CARD: Record<Light, string> = {
		green: 'bg-success text-success-content',
		amber: 'bg-warning text-warning-content',
		red: 'bg-error text-error-content'
	};
	const ORDER: Light[] = ['red', 'amber', 'green'];
</script>

<!-- C · Traffic light: a coloured card with a lit lamp (red now, amber not yet, green leave it). -->
<Shell name="C · Traffic light">
	{#snippet children(s)}
		<article class="mx-auto flex max-w-3xl flex-col gap-4">
			<div class="card shadow {CARD[s.light]}" aria-live="polite" aria-atomic="true">
				<div class="card-body flex-row items-start gap-4 p-5 sm:gap-6 sm:p-8">
					<div
						class="flex shrink-0 flex-col gap-2 rounded-full bg-neutral p-2 sm:p-3"
						aria-hidden="true"
					>
						{#each ORDER as l (l)}
							<span
								class="grid size-8 place-items-center rounded-full sm:size-12 {l === s.light
									? `${CARD[l]} ring-2 ring-neutral-content/60`
									: 'bg-neutral-content/15'}"
							>
								{#if l === s.light}<LightIcon light={l} class="size-5 sm:size-7" />{/if}
							</span>
						{/each}
					</div>
					<div class="min-w-0 space-y-2">
						<p class="text-sm font-bold tracking-wider uppercase">{s.lightWord}</p>
						<h1 class="text-4xl leading-tight font-black text-balance sm:text-5xl">{s.answer}</h1>
						{#if s.when}
							<p class="text-lg font-semibold">{s.when}</p>
						{/if}
						<p class="text-base text-pretty">{s.why}</p>
					</div>
				</div>
			</div>

			<!-- Three glanceable facts stay visible; the rest folds. -->
			<dl class="grid grid-cols-3 gap-2 text-center">
				<div class="rounded-box bg-base-100 p-3 shadow-sm">
					<dt class="text-xs text-base-content/80">On the ground</dt>
					<dd class="text-lg font-bold">{s.onGroundCm} cm</dd>
				</div>
				<div class="rounded-box bg-base-100 p-3 shadow-sm">
					<dt class="text-xs text-base-content/80">Coming</dt>
					<dd class="text-lg font-bold">{s.newSnow24hCm} cm</dd>
				</div>
				<div class="rounded-box bg-base-100 p-3 shadow-sm">
					<dt class="text-xs text-base-content/80">How sure</dt>
					<dd class="text-lg font-bold">{s.sure}</dd>
				</div>
			</dl>

			<details class="collapse-arrow collapse bg-base-100 shadow-sm">
				<summary class="collapse-title font-semibold">Details</summary>
				<div class="collapse-content">
					<DetailsBody {s} />
				</div>
			</details>
		</article>
	{/snippet}
</Shell>
