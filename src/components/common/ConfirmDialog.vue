<script setup lang="ts">
import { TriangleAlert } from 'lucide-vue-next'

const props = withDefaults(
  defineProps<{
    open: boolean
    title: string
    message: string
    confirmLabel?: string
    busy?: boolean
  }>(),
  { confirmLabel: 'Delete', busy: false },
)

const emit = defineEmits<{
  confirm: []
  cancel: []
}>()

function onConfirm() {
  if (!props.busy) emit('confirm')
}
function onCancel() {
  if (!props.busy) emit('cancel')
}
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="sheet-backdrop" @click.self="onCancel">
      <div class="sheet !max-w-md" role="alertdialog" aria-modal="true">
        <div class="flex items-start gap-3 px-5 pt-5">
          <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-danger/10 text-danger">
            <TriangleAlert :size="20" :stroke-width="1.8" />
          </div>
          <div class="min-w-0">
            <h2 class="font-display text-lg font-semibold">{{ title }}</h2>
            <p class="mt-1 text-sm leading-relaxed text-text-muted">{{ message }}</p>
          </div>
        </div>
        <div class="flex items-center justify-end gap-2 px-5 py-4">
          <button class="btn-ghost press !bg-transparent" :disabled="busy" @click="onCancel">Cancel</button>
          <button
            class="press flex items-center gap-1.5 rounded-full bg-danger px-4 py-2 text-sm font-semibold text-white disabled:opacity-50"
            :disabled="busy"
            @click="onConfirm"
          >
            {{ busy ? 'Deleting…' : confirmLabel }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
