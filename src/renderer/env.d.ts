import type { LibraryApi } from '../shared/library'

declare global {
  interface Window { api: LibraryApi }
}
