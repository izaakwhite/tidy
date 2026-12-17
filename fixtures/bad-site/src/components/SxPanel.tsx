import Box from '@mui/material/Box';

export default function SxPanel({ active }: { active: boolean }) {
  return (
    <Box className="sx-panel">
      <Box sx={{ textAlign: 'center', color: '#333' }}>Centered</Box>
      <Box sx={{ display: 'flex', gap: 1 }}>
        <span>Spaced</span>
      </Box>
      <Box sx={{ color: '#6B7280', fontSize: 14, fontWeight: 500 }}>Muted, medium</Box>
      <Box sx={{ p: 2 }}>Padded</Box>
      <Box sx={{ mt: 3, mx: 'auto', maxWidth: 0.5 }}>Narrow</Box>
      <Box sx={{ color: 'text.secondary', p: { xs: 1, md: 2 } }}>Themed</Box>
      <Box sx={{ bgcolor: active ? '#fff' : '#000' }}>Toggled</Box>
      <Box sx={{ textAlign: 'right', '&:hover': { color: '#2563eb' } }}>Hover me</Box>
      <Box sx={{ '&:hover': { opacity: 0.8 } }}>Only nested</Box>
    </Box>
  );
}
