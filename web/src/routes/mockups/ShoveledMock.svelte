<script lang="ts">
	// "It's shoveled" as the real page has it, without the API: it only toggles.
	let cleared = $state(false);
	let picking = $state(false);
</script>

<div class="space-y-2 text-sm">
	<div class="flex flex-wrap items-center gap-x-3 gap-y-2">
		{#if cleared}
			<p class="font-semibold">Cleared at 10:12 · no new snow since</p>
			<button type="button" class="link" onclick={() => (cleared = false)}>Undo</button>
		{:else}
			<button type="button" class="btn btn-outline btn-sm" onclick={() => (cleared = true)}>
				It's shoveled
			</button>
			<button
				type="button"
				class="btn btn-ghost btn-sm"
				aria-expanded={picking}
				onclick={() => (picking = !picking)}
			>
				Earlier…
			</button>
		{/if}
	</div>
	{#if picking && !cleared}
		<form
			class="flex flex-wrap items-end gap-2"
			onsubmit={(e) => {
				e.preventDefault();
				picking = false;
				cleared = true;
			}}
		>
			<label class="flex flex-col gap-1">
				When did you clear it?
				<input type="datetime-local" class="input input-sm" value="2026-12-10T08:00" />
			</label>
			<button type="submit" class="btn btn-sm">Save</button>
		</form>
	{/if}
</div>
