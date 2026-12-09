<script lang="ts">
  import { store, type View } from "../store.svelte";
  import { text } from "../strings.svelte";

  const items = $derived(
    (
      [
        ["apps", text.nav.apps],
        ["profiles", text.nav.profiles],
        ["wsl", text.nav.wsl],
        ["debloat", text.nav.debloat],
        ["tweaks", text.nav.tweaks],
        ["postinstall", text.nav.postinstall],
        ["queue", text.nav.queue],
        ["settings", text.nav.settings],
      ] as [View, string][]
    ).filter(([view]) => (view !== "wsl" && view !== "debloat") || store.platform?.os === "windows"),
  );

  const platformLine = $derived.by(() => {
    const p = store.platform;
    if (!p) return "";
    const system = p.distro?.name ?? (p.os === "windows" ? "Windows" : p.os);
    return `${system} · ${p.arch} · v${p.version}`;
  });
</script>

<aside class="flex w-56 shrink-0 flex-col border-r border-zinc-200 p-4 dark:border-zinc-800">
  <div class="mb-6 px-2">
    <h1 class="text-2xl font-semibold tracking-tight">In8</h1>
    <p class="text-xs text-zinc-500">{text.tagline}</p>
  </div>
  <nav class="flex flex-col gap-1">
    {#each items as [view, label] (view)}
      <!-- Reviewing a selection is the first step of the queue. -->
      {@const active = store.view === view || (view === "queue" && store.view === "run")}
      <button
        type="button"
        class="rounded-md px-3 py-2 text-left text-sm transition-colors
          {active ? 'bg-zinc-200 font-medium dark:bg-zinc-800' : 'hover:bg-zinc-100 dark:hover:bg-zinc-900'}"
        aria-current={active ? "page" : undefined}
        onclick={() => (store.view = view)}
      >
        <span class="flex w-full items-center gap-2">
          {label}
          {#if view === "queue" && store.busy}
            <span
              class="size-3 shrink-0 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent"
              aria-hidden="true"
            ></span>
            <span class="ml-auto text-xs text-zinc-500">{text.queue.working(store.tasksLeft)}</span>
          {/if}
        </span>
      </button>
    {/each}
  </nav>
  <div class="mt-auto px-2">
    <p class="text-xs text-zinc-500">{platformLine}</p>
    {#if store.update}
      <div class="mt-3 rounded-md border border-indigo-200 bg-indigo-50 p-2.5 text-xs text-indigo-800 dark:border-indigo-900 dark:bg-indigo-950/40 dark:text-indigo-200">
        <p>{text.update.available(store.update.version)}</p>
        {#if store.updateError}
          <p class="mt-1 text-red-600 dark:text-red-400">{store.updateError}</p>
        {/if}
        <button
          type="button"
          disabled={store.installingUpdate || store.busy}
          onclick={() => store.installUpdate()}
          class="mt-2 w-full rounded-md bg-indigo-600 px-2 py-1.5 text-xs font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
        >
          {store.installingUpdate ? text.update.installing : text.update.install}
        </button>
      </div>
    {/if}
  </div>
</aside>
