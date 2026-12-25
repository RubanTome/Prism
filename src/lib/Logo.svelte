<script lang="ts">
  let { size = 28 }: { size?: number } = $props();
</script>

<!-- The app icon without its background, see src-tauri/app-icon.svg -->
<svg width={size} height={size} viewBox="140 160 744 670" aria-hidden="true">
  <defs>
    <linearGradient id="prism-logo" x1="202" y1="0" x2="822" y2="0" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#ff4d5e" /><stop offset=".28" stop-color="#ffb02e" /><stop offset=".52" stop-color="#3ddc84" />
      <stop offset=".76" stop-color="#3d9bff" /><stop offset="1" stop-color="#9a5cff" />
    </linearGradient>
  </defs>
  <path d="M512 236 L822 766 H202 Z" fill="none" stroke="url(#prism-logo)" stroke-width="112" stroke-linejoin="round" />
</svg>
