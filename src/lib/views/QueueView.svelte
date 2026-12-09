<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import { store, type QueueBatch, type QueueTask } from "../store.svelte";
  import { failureReason, taskStatusLabels, text } from "../strings.svelte";

  /** Open logs, as "batch:task". */
  const expanded = new SvelteSet<string>();
  const hasFinished = $derived(store.batches.some((batch) => batch.finished));

  /** A finished real tweak whose change only shows up fully after signing out. */
  const signOutNeeded = $derived(
    store.batches.some(
      (batch) =>
        !batch.dryRun &&
        batch.tasks.some(
          (task) =>
            task.status === "done" &&
            task.id.startsWith("tweak-") &&
            store.tweaks.find((tweak) => `tweak-${tweak.id}` === task.id)?.signOut,
        ),
    ),
  );

  function logKey(batch: QueueBatch, task: QueueTask): string {
    return `${batch.id}:${task.id}`;
  }

  function toggleLog(key: string): void {
    if (expanded.has(key)) expanded.delete(key);
    else expanded.add(key);
  }

  function batchState(batch: QueueBatch): string {
    if (batch.finished) {
      const ran = batch.tasks.filter((task) => task.status !== "cancelled");
      const failed = ran.filter((task) => task.status === "failed" || task.status === "skipped").length;
      return text.queue.summary(ran.length - failed, failed);
    }
    return batch.tasks.some((task) => task.status !== "pending" && task.status !== "cancelled")
      ? text.queue.running
      : text.queue.waiting;
  }

  function statusClass(status: QueueTask["status"]): string {
    switch (status) {
      case "succeeded":
      case "done":
      case "removed":
      case "alreadyInstalled":
        return "text-emerald-600 dark:text-emerald-400";
      case "failed":
        return "text-red-600 dark:text-red-400";
      case "simulated":
        return "text-indigo-600 dark:text-indigo-400";
      default:
        return "text-zinc-500";
    }
  }
</script>

<div class="flex items-center gap-3">
  <h2 class="text-xl font-semibold">{text.queue.title}</h2>
  {#if hasFinished}
    <button
      type="button"
      onclick={() => store.clearFinished()}
      class="ml-auto rounded-md border border-zinc-300 px-3 py-1.5 text-sm hover:bg-zinc-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
    >
      {text.queue.clearFinished}
    </button>
  {/if}
</div>

{#if store.batches.length === 0}
  <p class="mt-6 text-sm text-zinc-500">{text.queue.empty}</p>
{/if}

{#if signOutNeeded}
  <p class="mt-6 rounded-md bg-zinc-100 p-3 text-sm text-zinc-600 dark:bg-zinc-900 dark:text-zinc-300">
    {text.queue.signOut}
  </p>
{/if}

{#each store.batches as batch (batch.id)}
  <section class="mt-6">
    <div class="mb-2 flex items-center gap-3">
      <h3 class="text-sm font-semibold">{text.queue.batch(batch.id)}</h3>
      {#if batch.dryRun}
        <span class="rounded bg-indigo-50 px-1.5 py-0.5 text-xs text-indigo-700 dark:bg-indigo-950/40 dark:text-indigo-300">
          {text.queue.simulation}
        </span>
      {/if}
      <span class="text-xs text-zinc-500">{batchState(batch)}</span>
    </div>

    <ul class="flex flex-col gap-2">
      {#each batch.tasks as task (task.id)}
        {@const key = logKey(batch, task)}
        {@const open = expanded.has(key) || task.status === "running"}
        <li
          class="rounded-lg border border-zinc-200 p-3 dark:border-zinc-800 {task.status === 'cancelled'
            ? 'opacity-50'
            : ''}"
        >
          <div class="flex items-center gap-3">
            {#if task.status === "running"}
              <span
                class="size-3 shrink-0 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent"
                aria-hidden="true"
              ></span>
            {/if}
            <span class="text-sm font-medium">{task.label}</span>
            <span class="text-xs {statusClass(task.status)}">
              {taskStatusLabels[task.status]}{task.exitCode !== null && task.status === "failed"
                ? ` (exit ${task.exitCode})`
                : ""}
            </span>
            {#if task.status === "pending"}
              <button
                type="button"
                title={text.queue.removeHint}
                onclick={() => store.cancelQueued(batch.id, task.id)}
                class="ml-auto text-xs text-zinc-500 hover:text-red-600 dark:hover:text-red-400"
              >
                {text.queue.remove}
              </button>
            {:else if task.status !== "cancelled"}
              <button
                type="button"
                onclick={() => toggleLog(key)}
                class="ml-auto text-xs text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200"
              >
                {open ? text.queue.hideLog : text.queue.showLog}
              </button>
            {/if}
          </div>
          {#if failureReason(task.exitCode)}
            <!-- Also after a success: "restart to finish" still installs the app. -->
            <p
              class="mt-1 text-sm {task.status === 'failed'
                ? 'text-red-600 dark:text-red-400'
                : 'text-amber-600 dark:text-amber-400'}"
            >
              {failureReason(task.exitCode)}
            </p>
          {/if}
          <code class="mt-2 block font-mono text-xs break-all text-zinc-500">{task.command}</code>
          {#if open && task.status !== "pending" && task.status !== "cancelled"}
            <pre
              class="mt-2 max-h-48 overflow-auto rounded bg-zinc-100 p-2 font-mono text-xs whitespace-pre-wrap dark:bg-zinc-900">{task
                .lines.length > 0
                ? task.lines.join("\n")
                : text.queue.noOutput}</pre>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/each}
