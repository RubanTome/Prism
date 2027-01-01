<script lang="ts">
  const paths = {
    lights: "M12 3 21 19H3Z M7.5 11 2 13 M15 8.500 22 6",
    hardware: "M7 7h10v10H7Z M10 3v4 M14 3v4 M10 17v4 M14 17v4 M3 10h4 M3 14h4 M17 10h4 M17 14h4",
    settings: "M4 7h9 M17 7h3 M4 17h3 M11 17h9 M15 5a2 2 0 1 0 0 4a2 2 0 1 0 0-4 M9 15a2 2 0 1 0 0 4a2 2 0 1 0 0-4",
    power: "M12 3v8 M6.500 6.800a8 8 0 1 0 11 0",
    minimize: "M7 12h10",
    maximize: "M7.500 7.500h9v9h-9Z",
    warning: "M12 4 21.500 20h-19Z M12 10v4.500 M12 17.300v.1",
    motherboard: "M4 4h16v16H4Z M8 8h5v5H8Z M16.500 7.500v6 M8 16.500h8.500",
    memory: "M3 7h18v8H3Z M6 15v2.500 M10 15v2.500 M14 15v2.500 M18 15v2.500 M7 10v2 M12 10v2 M17 10v2",
    gpu: "M3 5v14 M3 7h18v9H3 M9 9.300a2.200 2.200 0 1 0 0 4.400a2.200 2.200 0 1 0 0-4.400 M15.500 9.300a2.200 2.200 0 1 0 0 4.400a2.200 2.200 0 1 0 0-4.400 M7 16v2.500h6V16",
    cooler: "M12 3.500C9 7.500 6.500 10.500 6.500 14a5.500 5.500 0 0 0 11 0c0-3.500-2.500-6.500-5.500-10.500Z M12 16.500a2.500 2.500 0 0 1-2.500-2.500",
    case: "M4 4h16v16H4Z M12 10.500a1.500 1.500 0 1 0 0 3a1.500 1.500 0 1 0 0-3 M12 10.500c-1.500-2 0-4 2.500-3.500 M13.500 12c2-1.500 4 0 3.500 2.500 M12 13.500c1.500 2 0 4-2.500 3.500 M10.500 12c-2 1.500-4 0-3.500-2.500",
    keyboard: "M2.500 7h19v10h-19Z M6 10.300h.1 M9 10.300h.1 M12 10.300h.1 M15 10.300h.1 M18 10.300h.1 M8 13.800h8",
    mousepad: "M12 3.500a5 5 0 0 0-5 5v7a5 5 0 0 0 10 0v-7a5 5 0 0 0-5-5Z M12 7v3",
    monitor: "M3 5h18v11H3Z M12 16v4 M8 20h8",
    other: "M12 20V5 M9.500 7.500 12 4.500l2.500 3 M12 16l-5-3v-2.500 M12 13.500l5-3V8 M12 18.500a1 1 0 1 0 0 3a1 1 0 1 0 0-3",
    close: "M7.500 7.500l9 9 M16.500 7.500l-9 9",
  };
  let { name }: { name: keyof typeof paths } = $props();
</script>

<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>
