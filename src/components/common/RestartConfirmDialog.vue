<script setup lang="ts">
import { ref, watch } from 'vue'
import { TriangleAlert } from 'lucide-vue-next'

const props = withDefaults(
  defineProps<{
    open: boolean
    title: string
    message: string
  }>(),
  {},
)

const emit = defineEmits<{
  confirm: []
  cancel: []
}>()

/** Two-step verification: step 1 explains, step 2 requires an explicit check. */
const step = ref<1 | 2>(1)
const aware = ref(false)

watch(
  () => props.open,
  (open) => {
    if (open) {
      step.value = 1
      aware.value = false
    }
  },
)

function onCancel() {
  emit('cancel')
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

        <!-- Step 1: make sure this is intentional -->
        <div v-if="step === 1" class="flex items-center justify-end gap-2 px-5 py-4">
          <button class="btn-ghost press !bg-transparent" @click="onCancel">Keep my place</button>
          <button
            class="press rounded-full bg-surface-2 px-4 py-2 text-sm font-semibold text-text hover:bg-marmalade/15"
            @click="step = 2"
          >
            Continue
          </button>
        </div>

        <!-- Step 2: explicit acknowledgement -->
        <div v-else>
          <label class="mx-5 mb-1 mt-3 flex cursor-pointer items-start gap-2.5 rounded-2xl bg-surface-2/70 p-3 text-sm">
            <input v-model="aware" type="checkbox" class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--accent)]" />
            <span>I understand this starts the chapter again from the first paragraph and deletes my saved progress.</span>
          </label>
          <div class="flex items-center justify-end gap-2 px-5 py-4">
            <button class="btn-ghost press !bg-transparent" @click="onCancel">Cancel</button>
            <button
              class="press rounded-full bg-danger px-4 py-2 text-sm font-semibold text-white disabled:opacity-40"
              :disabled="!aware"
              @click="emit('confirm')"
            >
              Start from the beginning
            </button>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>
