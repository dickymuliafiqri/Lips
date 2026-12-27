<script setup lang="ts">
import { computed } from 'vue'
import { Download, ShieldAlert, X } from 'lucide-vue-next'
import { useUpdateStore } from '@/stores/update'
import { formatBytes } from '@/lib/format'
import { canNativeInstall, nativeCanInstallApk } from '@/lib/updater'

const update = useUpdateStore()

const installPermissionMissing = computed(
  () => canNativeInstall() && !nativeCanInstallApk(),
)

const canInstallNow = computed(() => update.status === 'ready' && canNativeInstall())

const notesLines = computed(() => (update.info?.notes ?? '').split('\n').slice(0, 60))
</script>

<template>
  <Teleport to="body">
    <div v-if="update.dialogOpen" class="sheet-backdrop" @click.self="update.closeDialog()">
      <div class="sheet !max-w-lg">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div class="min-w-0">
            <h2 class="font-display truncate text-xl font-semibold">Update available</h2>
            <p class="mt-0.5 truncate text-xs text-text-muted">
              v{{ update.info?.currentVersion }} → v{{ update.info?.latestVersion }}
              <template v-if="update.info?.apkSize"> · {{ formatBytes(update.info.apkSize) }}</template>
            </p>
          </div>
          <button
            class="rounded-full p-2 text-text-muted hover:bg-surface-2"
            :disabled="update.status === 'downloading'"
            @click="update.closeDialog()"
          >
            <X :size="18" />
          </button>
        </div>

        <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <div class="max-h-56 overflow-y-auto rounded-2xl bg-surface-2 px-4 py-3 text-xs leading-relaxed text-text-muted">
            <div v-for="(line, i) in notesLines" :key="i" class="whitespace-pre-wrap">
              {{ line }}
            </div>
          </div>

          <div v-if="update.status === 'downloading' || update.status === 'ready'">
            <div class="flex items-center justify-between text-xs text-text-muted">
              <span>Downloading the update…</span>
              <span class="tabular-nums">
                {{ formatBytes(update.downloaded) }} / {{ formatBytes(update.total) }} · {{ update.percent }}%
              </span>
            </div>
            <div class="mt-1.5 h-1.5 overflow-hidden rounded-full bg-surface-2">
              <div class="h-full rounded-full bg-marmalade transition-all" :style="{ width: `${update.percent}%` }" />
            </div>
          </div>

          <p v-if="update.error" class="rounded-xl bg-danger/10 px-3 py-2 text-sm text-danger">
            {{ update.error }}
          </p>

          <div
            v-if="update.status === 'ready' && installPermissionMissing"
            class="flex items-start gap-2 rounded-xl bg-marmalade/15 px-3 py-2 text-xs text-text"
          >
            <ShieldAlert :size="15" class="mt-0.5 shrink-0" />
            Android needs your permission to install this APK. Press Install, allow
            “Install unknown apps” for Lips in the settings that open, then press Install again.
          </div>
        </div>

        <div class="flex items-center justify-end gap-2 border-t border-border px-5 py-4">
          <button class="btn-ghost press !bg-transparent" @click="update.closeDialog()">Later</button>
          <button
            v-if="update.status === 'downloading'"
            class="btn-ghost press"
            @click="update.cancelDownload()"
          >
            Cancel download
          </button>
          <button
            v-else-if="update.status === 'ready'"
            class="btn-primary press"
            :disabled="!canInstallNow"
            @click="update.install()"
          >
            Install update
          </button>
          <button
            v-else
            class="btn-primary press"
            :disabled="update.status === 'checking'"
            @click="update.download()"
          >
            <Download :size="15" />
            {{ update.status === 'checking' ? 'Checking…' : 'Download update' }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
