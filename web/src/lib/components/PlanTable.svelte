<script lang="ts">
	import type { PlanChart } from '#lib/chart.ts';
	import { CONDITION_LABELS, formatCm, formatEffort } from '#lib/format.ts';

	let { chart }: { chart: PlanChart } = $props();
</script>

<!-- The chart's values, for anyone who cannot read the picture. -->
<details class="text-sm">
	<summary class="cursor-pointer text-base-content/80">Show as a table</summary>
	<table class="table mt-1 table-xs">
		<caption class="sr-only">Snow on the driveway if you leave it</caption>
		<thead>
			<tr>
				<th scope="col">Time</th>
				<th scope="col">Depth</th>
				<th scope="col">Snow</th>
				<th scope="col">To clear it</th>
			</tr>
		</thead>
		<tbody>
			{#each chart.points as p (p.x)}
				<tr>
					<td>{p.label}</td>
					<td>{formatCm(p.cm)}</td>
					<td>{p.condition === null ? '—' : CONDITION_LABELS[p.condition]}</td>
					<td>{p.effort ? formatEffort(p.effort) : '—'}</td>
				</tr>
			{/each}
		</tbody>
	</table>
</details>
