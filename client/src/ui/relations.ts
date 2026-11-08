import type { RelationSummary } from "../capture/port";

export function factCount(count: number): string {
  return `${count} ${count === 1 ? "Fact" : "Facts"}`;
}

export function confirmEraseRelation(relation: RelationSummary): string {
  const links = relation.links.length === 0 ? "" : ` and ${relation.links.length === 1 ? "its link" : `its ${relation.links.length} links`}`;
  return `Erase ${relation.name}? This destroys ${factCount(relation.facts)} about ${relation.name}${links}. What you said about yourself that mentions ${relation.name} stays. This cannot be undone.`;
}

export function confirmUnlink(name: string, other: string): string {
  return `Undo the link between ${name} and ${other}? The link is erased; the Facts about each name stay. This cannot be undone.`;
}

export function afterEraseRelation(relations: RelationSummary[], relationId: string): RelationSummary[] {
  const gone = relations.find((relation) => relation.relationId === relationId);
  const linkIds = new Set(gone?.links.map((link) => link.factId));
  return relations
    .filter((relation) => relation.relationId !== relationId)
    .map((relation) => ({ ...relation, links: relation.links.filter((link) => !linkIds.has(link.factId)) }));
}

export function afterUnlink(relations: RelationSummary[], factId: string): RelationSummary[] {
  return relations.map((relation) => ({ ...relation, links: relation.links.filter((link) => link.factId !== factId) }));
}

export function afterRename(relations: RelationSummary[], relationId: string, name: string): RelationSummary[] {
  const old = relations.find((relation) => relation.relationId === relationId);
  const linkIds = new Set(old?.links.map((link) => link.factId));
  return relations
    .map((relation) =>
      relation.relationId === relationId
        ? { ...relation, name }
        : { ...relation, links: relation.links.map((link) => (linkIds.has(link.factId) ? { ...link, name } : link)) },
    )
    .sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" }));
}
