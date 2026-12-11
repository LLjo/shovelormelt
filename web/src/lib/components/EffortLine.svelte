<script lang="ts">
	import { AREA_MAX, AREA_MIN, clampArea } from '#lib/area.ts';

	let {
		text,
		area,
		onarea
	}: {
		/** How much work: "about 30 min of work". */
		text: string;
		/** The driveway in m². */
		area: number;
		/** The user set a new size. */
		onarea: (m2: number) => void;
	} = $props();

	let editing = $state(false);

	// A change, not every keystroke: each size is one fetch.
	function change(e: Event & { currentTarget: HTMLInputElement }) {
		const m2 = e.currentTarget.valueAsNumber;
		if (!Number.isFinite(m2)) return;
		// Show the size that is used: 1 becomes 5, 49.6 becomes 50.
		e.currentTarget.value = String(clampArea(m2));
		onarea(m2);
	}
</script>

<!-- How much work, and for what size: the size is one tap away. -->
<div class="flex flex-wrap items-center gap-x-2 gap-y-2 border-t border-base-300 pt-3 text-base">
	<span class="font-semibold">{text}</span>
	<span class="text-base-content/80">for your</span>
	{#if editing}
		<form
			class="flex items-center gap-2"
			onsubmit={(e) => {
				e.preventDefault();
				editing = false;
			}}
		>
			<label class="input input-sm w-32">
				<span class="sr-only">Driveway size</span>
				<input
					type="number"
					inputmode="numeric"
					min={AREA_MIN}
					max={AREA_MAX}
					value={area}
					onchange={change}
					{@attach (input) => input.focus()}
				/>
				<span>m²</span>
			</label>
			<button type="submit" class="btn btn-sm">Done</button>
		</form>
	{:else}
		<button type="button" class="link font-semibold" onclick={() => (editing = true)}>
			{area} m² driveway
		</button>
	{/if}
</div>
