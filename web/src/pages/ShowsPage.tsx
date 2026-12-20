import { useState } from "react";
import { Tv } from "lucide-react";
import { api } from "../api/client";
import type { ShowSort } from "../api/types";
import { useDebounced } from "../lib/hooks";
import { usePagedList } from "../lib/paging";
import { useAuth } from "../context/AuthContext";
import { BrowseGrid, useGenreMemory } from "../components/BrowseGrid";
import { SearchField, SelectField } from "../components/ui";

const SORTS: { id: ShowSort; label: string }[] = [
  { id: "added", label: "Recently added" },
  { id: "title", label: "Title A–Z" },
  { id: "year", label: "First aired" },
];

export function ShowsPage() {
  const { libraryRevision } = useAuth();
  const [search, setSearch] = useState("");
  const [genre, setGenre] = useState("");
  const [sort, setSort] = useState<ShowSort>("added");
  const q = useDebounced(search.trim(), 250);

  const list = usePagedList(
    (offset, limit, signal) => api.shows({ q, genre, sort, limit, offset }, signal),
    [q, genre, sort, libraryRevision],
  );
  const genres = useGenreMemory("shows", list.items);

  return (
    <BrowseGrid
      title="TV Shows"
      noun="show"
      icon={Tv}
      list={list}
      genres={genres}
      genre={genre}
      onGenre={setGenre}
      filtered={q !== "" || genre !== ""}
      emptyHint="Add a TV library in Settings. Bopfin groups episodes into shows and seasons from their folder and file names."
      toolbar={
        <>
          <SearchField value={search} onChange={setSearch} placeholder="Search shows" className="min-w-0 flex-1 sm:w-64 sm:flex-none" />
          <SelectField value={sort} options={SORTS} onChange={setSort} label="Sort shows" className="w-44" />
        </>
      }
    />
  );
}
