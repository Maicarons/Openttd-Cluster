<script setup lang="ts">
import { computed, onMounted, ref } from "vue";

type GitHubAsset = {
  id: number;
  name: string;
  browser_download_url: string;
};

type GitHubRelease = {
  name: string | null;
  tag_name: string;
  html_url: string;
  published_at: string | null;
  body: string | null;
  assets: GitHubAsset[];
};

const props = withDefaults(
  defineProps<{
    repo: string;
    branch?: string;
    heading?: string;
    loadingText?: string;
    missingReleaseText?: string;
    errorText?: string;
    noAssetsText?: string;
    sourceHeading?: string;
    sourceDescription?: string;
    sourceZipLabel?: string;
    sourceTarLabel?: string;
  }>(),
  {
    branch: "main",
    heading: "Latest release",
    loadingText: "Loading release metadata...",
    missingReleaseText: "No release has been published yet.",
    errorText: "Could not load release metadata.",
    noAssetsText: "This release has no attached assets.",
    sourceHeading: "Source archive",
    sourceDescription: "Direct archive links for the current repository state.",
    sourceZipLabel: "Source zip",
    sourceTarLabel: "Source tar.gz",
  },
);

const loading = ref(true);
const error = ref("");
const release = ref<GitHubRelease | null>(null);

const sourceZip = computed(
  () => `https://github.com/${props.repo}/archive/refs/heads/${props.branch}.zip`,
);
const sourceTar = computed(
  () => `https://github.com/${props.repo}/archive/refs/heads/${props.branch}.tar.gz`,
);
const releasesPage = computed(() => `https://github.com/${props.repo}/releases`);
const publishedAt = computed(() => {
  if (!release.value?.published_at) {
    return "";
  }

  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(release.value.published_at));
});
const releaseLabel = computed(() => {
  if (!release.value) {
    return "";
  }

  return release.value.name?.trim() || release.value.tag_name;
});

onMounted(async () => {
  try {
    const response = await fetch(
      `https://api.github.com/repos/${props.repo}/releases/latest`,
      {
        headers: {
          Accept: "application/vnd.github+json",
        },
      },
    );

    if (response.status === 404) {
      release.value = null;
      return;
    }

    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }

    release.value = (await response.json()) as GitHubRelease;
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err);
  } finally {
    loading.value = false;
  }
});
</script>

<template>
  <div class="download-grid">
    <section class="download-card">
      <h2>{{ heading }}</h2>

      <p v-if="loading">{{ loadingText }}</p>
      <p v-else-if="error">{{ errorText }} {{ error }}</p>
      <template v-else-if="release">
        <p class="download-meta">
          {{ releaseLabel }}
          <span v-if="publishedAt"> - {{ publishedAt }}</span>
        </p>
        <p v-if="release.body" class="download-body">
          {{ release.body.split("\n", 1)[0] }}
        </p>
        <div v-if="release.assets.length" class="download-buttons">
          <a
            v-for="asset in release.assets"
            :key="asset.id"
            class="VPButton medium"
            :href="asset.browser_download_url"
            rel="noreferrer"
            target="_blank"
          >
            {{ asset.name }}
          </a>
        </div>
        <p v-else>{{ noAssetsText }}</p>
      </template>
      <p v-else>{{ missingReleaseText }}</p>
      <div class="download-buttons">
        <a class="VPButton medium alt" :href="releasesPage" rel="noreferrer" target="_blank">
          Open releases page
        </a>
      </div>
    </section>

    <section class="download-card">
      <h2>{{ sourceHeading }}</h2>
      <p>{{ sourceDescription }}</p>
      <div class="download-buttons">
        <a class="VPButton medium" :href="sourceZip" rel="noreferrer" target="_blank">
          {{ sourceZipLabel }}
        </a>
        <a class="VPButton medium" :href="sourceTar" rel="noreferrer" target="_blank">
          {{ sourceTarLabel }}
        </a>
      </div>
    </section>
  </div>
</template>

<style scoped>
.download-grid {
  display: grid;
  gap: 1rem;
}

@media (min-width: 768px) {
  .download-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

.download-card {
  border: 1px solid var(--vp-c-divider);
  border-radius: 16px;
  padding: 1.25rem;
  background: var(--vp-c-bg-soft);
}

.download-meta {
  font-weight: 600;
  margin-bottom: 0.75rem;
}

.download-body {
  color: var(--vp-c-text-2);
}

.download-buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.75rem;
  margin-top: 1rem;
}
</style>
