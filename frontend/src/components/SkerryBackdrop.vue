<template>
  <!-- The reef follows the 512px app mark. Only the water extends beyond the icon. -->
  <svg
    class="skerry-backdrop"
    :class="{ 'is-hidden': !visible }"
    viewBox="-420 145 1020 367"
    preserveAspectRatio="xMaxYMin meet"
    aria-hidden="true"
    focusable="false"
  >
    <g fill="currentColor">
      <path d="M30 317 64 287 103 274 128 257 189 244 213 212 219 206 327 181 376 187 393 218 416 230 429 255 449 271 471 296 482 314 491 319 362 324 200 329Z" />
      <path fill="var(--bg-base)" opacity=".38" d="M30 317 64 287 103 274 128 257 189 244 213 212 230 218 221 238 196 271 150 288 121 308 84 305Z" />
      <path fill="var(--bg-base)" opacity=".76" d="M213 212 219 206 327 181 376 187 331 203 303 221 221 238 230 218Z" />
      <path fill="var(--bg-base)" opacity=".25" d="M393 218 416 230 429 255 449 271 416 262 403 248 377 233Z" />
    </g>
    <path fill="var(--swell)" d="M-420 378C-230 380 -98 298 85 314S269 329 382 321 504 326 600 306V690H-420Z" />
    <path fill="var(--foam)" d="M-35 322Q8 310 70 310T135 300L120 309Q163 284 179 292L171 299 193 296 180 304 195 305Q171 313 220 309C244 309 246 320 315 314L288 319C345 310 353 325 403 321Q350 321 317 322C261 330 251 310 203 320Q226 330 274 325C190 344 140 301 -35 322Z" />
    <path fill="var(--tide)" d="M-420 412C-221 433 -94 354 99 381S285 331 600 348V690H-420Z" />
    <path fill="var(--deep)" d="M-10 518C97 451 142 453 233 448S426 387 512 371Q566 361 600 366V690H-420V630Q-140 610 -10 518Z" />
  </svg>
</template>

<script setup lang="ts">
withDefaults(defineProps<{ visible?: boolean }>(), { visible: true })
</script>

<style scoped>
.skerry-backdrop {
  --swell: #086579;
  --tide: #80d6d6;
  --deep: #4477bd;
  --foam: #fff;
  position: absolute;
  bottom: 0;
  right: 0;
  width: min(74vw, 98vh, 1420px);
  height: auto;
  color: #1e3358;
  opacity: .20;
  mask-image: linear-gradient(to right, transparent 4%, #000 54%);
  pointer-events: none;
  user-select: none;
  transition: opacity 260ms var(--ease-emphasized);
}
.skerry-backdrop.is-hidden {
  opacity: 0 !important;
}
:root[data-os="windows"][data-theme="light"] .skerry-backdrop {
  opacity: .14;
}
:root[data-theme="dark"] .skerry-backdrop {
  color: #8eb2dc;
  --swell: #3fa2b8;
  --tide: #1b697c;
  --deep: #4672ba;
  --foam: var(--bg-base);
  opacity: .24;
}
:root[data-theme="eye-care"] .skerry-backdrop {
  color: #264838;
  --swell: #356e59;
  --tide: #8eb891;
  --deep: #507d6d;
  --foam: #f4ffec;
  opacity: .18;
}
@media (max-width: 768px) {
  /* Extend the water under the dock without stretching the reef. */
  .skerry-backdrop { width: min(148vw, 140vh); right: -6vw; aspect-ratio: 1020 / 466; }
}
@media print, (forced-colors: active), (prefers-reduced-transparency: reduce) {
  .skerry-backdrop { display: none; }
}
</style>
