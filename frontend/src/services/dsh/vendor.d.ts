// Published 0.2.2-rc.5 clients have non-ESM browser wrappers. Their exact
// headless distribution is audited in vendor/dsh/manifest.json; wire validation
// remains in those upstream modules, and presentation contracts are in types.ts.
declare module '@/vendor/dsh/*'
