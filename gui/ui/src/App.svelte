<script lang="ts">
  // Charpente : écran d'attente, ou menu + page + barre d'enregistrement.
  import type { Component } from "svelte";
  import { S, start, refreshStatus } from "./lib/store.svelte.ts";
  import Gate from "./components/Gate.svelte";
  import SaveBar from "./components/SaveBar.svelte";
  import Status from "./pages/Status.svelte";
  import Categories from "./pages/Categories.svelte";
  import Domains from "./pages/Domains.svelte";
  import Search from "./pages/Search.svelte";
  import Accounts from "./pages/Accounts.svelte";
  import Updates from "./pages/Updates.svelte";

  const PAGES: Record<string, [title: string, page: Component]> = {
    "etat": ["État", Status],
    "categories": ["Catégories", Categories],
    "domaines": ["Domaines", Domains],
    "recherche": ["Recherche sécurisée", Search],
    "comptes": ["Comptes et horaires", Accounts],
    "mises-a-jour": ["Mises à jour", Updates],
  };

  let hash = $state(location.hash.slice(1));
  const page = $derived(Object.hasOwn(PAGES, hash) ? hash : "etat");
  const Page = $derived(PAGES[page][1]);

  // état relu toutes les secondes pendant une mise à jour des listes,
  // toutes les 5 s sur la page État, et sinon pas du tout
  const delay = $derived(
    S.gate ? 0 : S.status.lists.running ? 1000 : page === "etat" ? 5000 : 0);

  $effect(() => {
    if (!delay) return;
    const timer = setInterval(() => {
      if (!document.hidden || S.status.lists.running) refreshStatus();
    }, delay);
    return () => clearInterval(timer);
  });

  function navigate() {
    hash = location.hash.slice(1);
    window.scrollTo(0, 0);
  }

  start();
</script>

<svelte:window onhashchange={navigate} />

{#if S.gate}
  <Gate />
{:else}
  <div class="app">
    <nav class="side">
      <div class="brand"><img src="/logo.png" alt=""><span>KidWarden</span></div>
      {#each Object.entries(PAGES) as [id, [title]] (id)}
        <a href="#{id}" class={{ active: id === page }}>{title}</a>
      {/each}
      <div class="side-foot">kidwardend {S.status.daemon_version} · révision {S.revision}</div>
    </nav>
    <main class="page"><Page /></main>
  </div>
  <SaveBar />
{/if}

{#if S.toast}
  <div class={["toast", S.toast.error && "error"]}>{S.toast.text}</div>
{/if}
