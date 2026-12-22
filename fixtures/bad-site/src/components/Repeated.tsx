import Box from '@mui/material/Box';

export default function Repeated() {
  return (
    <section>
      <span style={{ letterSpacing: '0.2em', textTransform: 'uppercase' }}>New</span>
      <span style={{ textTransform: 'uppercase', letterSpacing: '0.2em' }}>Sale</span>
      <Box sx={{ letterSpacing: '0.2em', textTransform: 'uppercase' }}>Soon</Box>
    </section>
  );
}
