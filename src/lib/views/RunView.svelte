<script lang="ts">
  import { message, store } from "../store.svelte";
  import { sourceLabel, text, wslActionLabel } from "../strings.svelte";

  const advancedDebloat = $derived(store.selectedDebloat.filter((item) => item.level === "advanced"));
  let confirmedAdvanced = $state(false);
  /** Native Linux installs go through pkexec: one password prompt for the run. */
  const asksPassword = $derived(
    store.platform?.os === "linux" &&
      (store.setupFlatpak ||
        store.selectedApps.some((app) => {
          const resolution = store.resolutionFor(app);
          return resolution?.status === "available" && ["apt", "dnf", "pacman"].includes(resolution.manager);
        })),
  );
  const postItems = $derived(
    [...store.postSelected].map((key) => {
      const [id, target] = key.split("@");
      const name = store.postTasks.find((task) => task.id === id)?.name ?? id;
      const where = target === "wsl" ? text.targets.wsl : text.postinstall.hostLabel(store.isWindows);
      return { key, label: text.postinstall.reviewLabel(name, where) };
    }),
  );
  let restarting = $state(false);
  let adminDeclined = $state(false);
  let adminError = $state<string | null>(null);

  const startLabel = $derived(
    store.busy
      ? store.dryRun
        ? text.run.addSimulation
        : text.run.addToQueue
      : store.dryRun
        ? text.run.simulate
        : text.run.start,
  );

  async function restartAsAdmin(): Promise<void> {
    restarting = true;
    adminDeclined = false;
    adminError = null;
    try {
      adminDeclined = !(await store.restartAsAdmin());
    } catch (error) {
      adminError = message(error);
    } finally {
      restarting = false;
    }
  }

  async function start(): Promise<void> {
    if (await store.enqueue()) {
      confirmedAdvanced = false;
      store.view = "queue";
    }
  }

  function back(): void {
    store.enqueueError = null;
    store.view = store.previousView;
  }
</script>

<div class="flex items-center gap-3">
  <button
    type="button"
    onclick={back}
    class="rounded-md px-2 py-1 text-sm text-zinc-500 hover:bg-zinc-100 disabled:opacity-50 dark:hover:bg-zinc-800"
  >
    ← {text.run.back}
  </button>
  <h2 class="text-xl font-semibold">{text.run.title}</h2>
</div>

{#if store.selectionCount === 0}
  <p class="mt-6 text-sm text-zinc-500">{text.run.empty}</p>
{:else}
  {#if store.needsAdmin}
    <div class="mt-6 flex flex-wrap items-center gap-3 rounded-md bg-amber-50 p-3 text-sm text-amber-800 dark:bg-amber-950/40 dark:text-amber-200">
      <p class="flex-1">{text.run.needsAdmin}</p>
      <button
        type="button"
        disabled={restarting || store.busy}
        onclick={restartAsAdmin}
        class="rounded-md bg-amber-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-amber-500 disabled:opacity-50"
      >
        {text.run.restartAsAdmin}
      </button>
      {#if adminDeclined}
        <p class="w-full text-xs">{text.run.adminDeclined}</p>
      {/if}
      {#if adminError}
        <p class="w-full text-xs">{adminError}</p>
      {/if}
    </div>
  {/if}

  {#if asksPassword}
    <p class="mt-6 rounded-md bg-zinc-100 p-3 text-sm text-zinc-600 dark:bg-zinc-900 dark:text-zinc-300">
      {text.run.askPassword}
    </p>
  {/if}

  <ul class="mt-6 divide-y divide-zinc-200 rounded-lg border border-zinc-200 dark:divide-zinc-800 dark:border-zinc-800">
    {#if store.repairWinget}
      <li class="flex items-center gap-3 px-4 py-2 text-sm">
        <span class="font-medium">{text.run.repairWinget}</span>
      </li>
    {/if}
    {#if store.setupFlatpak}
      <li class="flex items-center gap-3 px-4 py-2 text-sm">
        <span class="font-medium">{text.run.setupFlatpak}</span>
      </li>
    {/if}
    {#each store.selectedTweaks as tweak (tweak.id)}
      {@const name = tweak.option ? `${tweak.name}: ${tweak.option}` : tweak.name}
      <li class="flex items-center gap-3 px-4 py-2 text-sm">
        <span class="font-medium">
          {store.tweakChoices.get(tweak.id) === "revert" ? text.run.revertLabel(name) : name}
        </span>
        {#if tweak.requiresAdmin}
          <span class="text-xs text-amber-600 dark:text-amber-400">{text.tweaks.admin}</span>
        {/if}
        <span class="ml-auto text-xs text-zinc-400">{text.run.groups.tweaks}</span>
      </li>
    {/each}
    {#each store.selectedDebloat as item (item.id)}
      <li class="flex items-center gap-3 px-4 py-2 text-sm">
        <span class="font-medium">{text.run.groups.debloat}: {item.name}</span>
        {#if item.level === "advanced"}
          <span class="text-xs text-amber-600 dark:text-amber-400">{text.debloat.advanced}</span>
        {/if}
        {#if item.requiresAdmin}
          <span class="text-xs text-amber-600 dark:text-amber-400">{text.tweaks.admin}</span>
        {/if}
        <span class="ml-auto text-xs text-zinc-400">
          {item.capability ? text.debloat.feature : item.winget || item.arp ? "winget" : "Appx"}
        </span>
      </li>
    {/each}
    {#each store.selectedApps as app (app.id)}
      {@const target = store.targetOf(app)}
      {@const resolution = store.resolutionFor(app)}
      <li class="flex items-center gap-3 px-4 py-2 text-sm">
        <span class="font-medium">{app.name}</span>
        {#if resolution?.status === "available"}
          <span class="text-zinc-500">{resolution.package}</span>
        {/if}
        <span class="ml-auto text-xs text-zinc-400">{sourceLabel(app, target)}</span>
      </li>
    {/each}
    {#each store.pendingWslActions as action (action.kind)}
      <li class="flex items-center gap-3 px-4 py-2 text-sm">
        <span class="font-medium">{wslActionLabel(action)}</span>
        <span class="ml-auto text-xs text-zinc-400">{text.targets.wsl}</span>
      </li>
    {/each}
    {#each postItems as item (item.key)}
      <li class="flex items-center gap-3 px-4 py-2 text-sm">
        <span class="font-medium">{item.label}</span>
        <span class="ml-auto text-xs text-zinc-400">{text.run.groups.postinstall}</span>
      </li>
    {/each}
  </ul>

  {#if advancedDebloat.length > 0}
    <label class="mt-6 flex items-start gap-3 rounded-md border border-amber-300 p-3 dark:border-amber-800">
      <input type="checkbox" bind:checked={confirmedAdvanced} class="mt-1 accent-amber-500" />
      <span class="text-sm">{text.run.confirmAdvanced(advancedDebloat.map((item) => item.name))}</span>
    </label>
  {/if}

  <label class="mt-6 flex items-start gap-3">
    <input type="checkbox" bind:checked={store.dryRun} class="mt-1 accent-indigo-500" />
    <span>
      <span class="block text-sm font-medium">{text.run.dryRun}</span>
      <span class="block text-xs text-zinc-500">{text.run.dryRunHint}</span>
    </span>
  </label>

  {#if store.enqueueError}
    <p class="mt-6 rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-950/40 dark:text-red-300">
      {store.enqueueError}
    </p>
  {/if}

  {#if store.busy}
    <p class="mt-6 text-sm text-zinc-500">{text.run.queueBusy}</p>
  {/if}

  <button
    type="button"
    disabled={store.enqueuing || (advancedDebloat.length > 0 && !confirmedAdvanced)}
    onclick={start}
    class="mt-6 rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
  >
    {startLabel}
  </button>
{/if}
