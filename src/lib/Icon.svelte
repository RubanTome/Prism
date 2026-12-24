<script lang="ts">
  const paths = {
    lights: "M12 3 21 19H3Z M7.5 11 2 13 M15 8.500 22 6",
    hardware: "M7 7h10v10H7Z M10 3v4 M14 3v4 M10 17v4 M14 17v4 M3 10h4 M3 14h4 M17 10h4 M17 14h4",
    settings: "M4 7h9 M17 7h3 M4 17h3 M11 17h9 M15 5a2 2 0 1 0 0 4a2 2 0 1 0 0-4 M9 15a2 2 0 1 0 0 4a2 2 0 1 0 0-4",
    power: "M12 3v8 M6.500 6.800a8 8 0 1 0 11 0",
    minimize: "M7 12h10",
    maximize: "M7.500 7.500h9v9h-9Z",
    close: "M7.500 7.500l9 9 M16.500 7.500l-9 9",
  };
  let { name }: { name: keyof typeof paths } = $props();
</script>

<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>
