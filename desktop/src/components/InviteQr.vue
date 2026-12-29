<script setup lang="ts">
import { computed } from 'vue';
import qrcode from 'qrcode-generator';

// Quiet zone in modules drawn as a white margin around the matrix.
const QUIET_ZONE = 4;

interface MatrixCell {
  key: string;
  x: number;
  y: number;
}

interface InviteMatrix {
  total: number;
  cells: MatrixCell[];
}

const props = withDefaults(defineProps<{ value: string; size?: number }>(), { size: 180 });

const matrix = computed<InviteMatrix>(() => {
  if (props.value.length === 0) return { total: 0, cells: [] };
  try {
    const qr = qrcode(0, 'M');
    qr.addData(props.value);
    qr.make();
    const count = qr.getModuleCount();
    const cells: MatrixCell[] = [];
    for (let row = 0; row < count; row += 1) {
      for (let col = 0; col < count; col += 1) {
        if (!qr.isDark(row, col)) continue;
        const x = col + QUIET_ZONE;
        const y = row + QUIET_ZONE;
        cells.push({ key: `${x}-${y}`, x, y });
      }
    }
    return { total: count + QUIET_ZONE * 2, cells };
  } catch {
    return { total: 0, cells: [] };
  }
});
</script>

<template>
  <figure v-if="matrix.total > 0" class="invite-qr">
    <div class="invite-qr__card">
      <svg
        class="invite-qr__svg"
        :style="{ width: `${size}px` }"
        :viewBox="`0 0 ${matrix.total} ${matrix.total}`"
        role="img"
        aria-label="QR-код приглашения"
        shape-rendering="crispEdges"
      >
        <rect :width="matrix.total" :height="matrix.total" fill="#ffffff" />
        <rect
          v-for="cell in matrix.cells"
          :key="cell.key"
          :x="cell.x"
          :y="cell.y"
          width="1"
          height="1"
          fill="#0b1220"
        />
      </svg>
    </div>
    <figcaption class="invite-qr__caption">
      Отсканируйте QR-код в приложении Strandis на телефоне
    </figcaption>
  </figure>
</template>

<style scoped lang="scss">
.invite-qr {
  display: flex;
  flex-direction: column;
  align-items: center;
  flex: none;
  gap: 7px;
  width: 100%;
  max-width: 204px;
  margin: 0;
}

.invite-qr__card {
  padding: 8px;
  border: 1px solid var(--border-strong);
  border-radius: 12px;
  background: #ffffff;
  box-shadow: var(--shadow-card);
}

.invite-qr__svg {
  display: block;
  max-width: 100%;
  height: auto;
  aspect-ratio: 1 / 1;
  border-radius: 4px;
}

.invite-qr__caption {
  color: var(--text-faint);
  font-size: 11.5px;
  line-height: 1.4;
  text-align: center;
}
</style>
