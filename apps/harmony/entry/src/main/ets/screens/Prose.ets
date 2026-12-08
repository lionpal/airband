// What an agent wrote, drawn as it was meant (Prose.swift): the core reads its Markdown into blocks and spans
// (`prose`, `proseLine`); this only draws them.
import {
  ProseBlock, ProseBlock_Paragraph, ProseBlock_Heading, ProseBlock_List, ProseBlock_Code, ProseBlock_Quote,
  ProseBlock_Table, ProseBlock_Rule, ProseSpan, ProseItem, ProseCell, prose, proseLine
} from '../core/airband_radio';
import { Palette, Inter } from '../core/Theme';

// Receipt and attachment updates can recreate a row with exactly the same text.
class ParsedText<T> {
  private entries: Map<string, Array<T>> = new Map<string, Array<T>>();

  read(text: string, parse: (source: string) => Array<T>): Array<T> {
    let result = this.entries.get(text);
    if (result === undefined) {
      result = parse(text);
      if (this.entries.size >= 200) {
        this.entries.delete(this.entries.keys().next().value);
      }
    } else {
      this.entries.delete(text);
    }
    this.entries.set(text, result);
    return result;
  }
}

const inlineCache = new ParsedText<ProseSpan>();
const blockCache = new ParsedText<ProseBlock>();

function family(s: ProseSpan, base: string): string {
  if (s.code) {
    return 'monospace';
  }
  return s.strong ? Inter.bold : base;
}

/** One line of spans: strong, emphasis, struck through, code and links as they are marked. */
@ComponentV2
export struct Spans {
  @Param spans: Array<ProseSpan> = [];
  @Param textSize: number = 17;
  @Param colour: string = Palette.ink;
  @Param base: string = Inter.regular;
  @Param lines: number = -1;
  /** He can hold it to select and copy its words. */
  @Param selectable: boolean = false;

  build() {
    Text() {
      ForEach(this.spans, (s: ProseSpan) => {
        Span(s.text)
          .fontSize(s.code ? this.textSize - 2 : this.textSize)
          .fontFamily(family(s, this.base))
          .fontStyle(s.emphasis ? FontStyle.Italic : FontStyle.Normal)
          .fontColor(s.link !== null ? Palette.read : this.colour)
          .decoration({ type: s.strike ? TextDecorationType.LineThrough : TextDecorationType.None })
      })
    }
    .fontSize(this.textSize)
    .fontColor(this.colour)
    .lineHeight(this.textSize + 5)
    .maxLines(this.lines > 0 ? this.lines : 100000)
    .textOverflow({ overflow: TextOverflow.Ellipsis })
    .copyOption(this.selectable ? CopyOptions.LocalDevice : CopyOptions.None)
  }
}

/** A message's words on one line's terms: Markdown's inline marks, no blocks. */
@ComponentV2
export struct ProseLine {
  @Param text: string = '';
  @Param textSize: number = 17;
  @Param colour: string = Palette.ink;
  @Param base: string = Inter.regular;
  @Param lines: number = -1;

  @Computed
  get parsedSpans(): Array<ProseSpan> {
    return inlineCache.read(this.text, proseLine);
  }

  build() {
    Spans({ spans: this.parsedSpans, textSize: this.textSize, colour: this.colour, base: this.base, lines: this.lines })
  }
}

/** A message whole: its paragraphs, headings, lists, code, quotes and tables. */
@ComponentV2
export struct Prose {
  @Param text: string = '';
  @Param textSize: number = 17;
  @Param colour: string = Palette.ink;
  @Param selectable: boolean = false;

  @Computed
  get parsedBlocks(): Array<ProseBlock> {
    return blockCache.read(this.text, prose);
  }

  build() {
    Blocks({ blocks: this.parsedBlocks, textSize: this.textSize, colour: this.colour, selectable: this.selectable })
  }
}

@ComponentV2
struct Blocks {
  @Param blocks: Array<ProseBlock> = [];
  @Param textSize: number = 17;
  @Param colour: string = Palette.ink;
  @Param selectable: boolean = false;

  build() {
    Column({ space: 10 }) {
      ForEach(this.blocks, (b: ProseBlock) => {
        if (b instanceof ProseBlock_Paragraph) {
          Spans({ spans: (b as ProseBlock_Paragraph).spans, textSize: this.textSize, colour: this.colour, selectable: this.selectable })
        } else if (b instanceof ProseBlock_Heading) {
          Spans({
            spans: (b as ProseBlock_Heading).spans,
            textSize: this.textSize + Math.max(0, 4 - (b as ProseBlock_Heading).level),
            colour: this.colour,
            base: Inter.bold,
            selectable: this.selectable
          })
        } else if (b instanceof ProseBlock_List) {
          ListBlock({ list: b as ProseBlock_List, textSize: this.textSize, colour: this.colour })
        } else if (b instanceof ProseBlock_Code) {
          Scroll() {
            Text((b as ProseBlock_Code).text)
              .fontFamily('monospace')
              .fontSize(this.textSize - 3)
              .fontColor(Palette.soft)
              .copyOption(this.selectable ? CopyOptions.LocalDevice : CopyOptions.None)
          }
          .scrollable(ScrollDirection.Horizontal)
          .scrollBar(BarState.Off)
          .width('100%')
          .padding(12)
          .backgroundColor(Palette.field)
          .borderRadius(10)
        } else if (b instanceof ProseBlock_Quote) {
          Row() {
            Blocks({ blocks: (b as ProseBlock_Quote).blocks, textSize: this.textSize, colour: Palette.soft, selectable: this.selectable })
          }
          .padding({ left: 12 })
          .border({ width: { left: 3 }, color: Palette.raised })
        } else if (b instanceof ProseBlock_Table) {
          TableBlock({ table: b as ProseBlock_Table, textSize: this.textSize - 2, colour: this.colour })
        } else if (b instanceof ProseBlock_Rule) {
          Divider().color(Palette.raised).strokeWidth(1)
        }
      })
    }
    .alignItems(HorizontalAlign.Start)
  }
}

@ComponentV2
struct ListBlock {
  @Param list: ProseBlock_List | null = null;
  @Param textSize: number = 17;
  @Param colour: string = Palette.ink;

  mark(i: number): string {
    const l = this.list;
    if (l === null || l.start === null) {
      return '•';
    }
    return (l.start + i).toString() + '.';
  }

  build() {
    if (this.list !== null) {
      Column({ space: 6 }) {
        ForEach(this.list.items, (item: ProseItem, i: number) => {
          Row({ space: 8 }) {
            Text(this.mark(i)).fontSize(this.textSize).fontColor(Palette.quiet).fontFamily(Inter.medium)
            Column() {
              Blocks({ blocks: item.blocks, textSize: this.textSize, colour: this.colour })
            }
            .layoutWeight(1)
            .alignItems(HorizontalAlign.Start)
          }
          .alignItems(VerticalAlign.Top)
        })
      }
      .alignItems(HorizontalAlign.Start)
    }
  }
}

@ComponentV2
struct TableBlock {
  @Param table: ProseBlock_Table | null = null;
  @Param textSize: number = 15;
  @Param colour: string = Palette.ink;

  build() {
    if (this.table !== null) {
      Scroll() {
        Column() {
          Row() {
            ForEach(this.table.head, (c: ProseCell) => {
              Spans({ spans: c.spans, textSize: this.textSize, colour: this.colour, base: Inter.semibold })
                .padding(6)
                .constraintSize({ minWidth: 80 })
            })
          }
          .backgroundColor(Palette.raised)
          ForEach(this.table.rows, (row: Array<ProseCell>) => {
            Row() {
              ForEach(row, (c: ProseCell) => {
                Spans({ spans: c.spans, textSize: this.textSize, colour: this.colour })
                  .padding(6)
                  .constraintSize({ minWidth: 80 })
              })
            }
          })
        }
        .alignItems(HorizontalAlign.Start)
      }
      .scrollable(ScrollDirection.Horizontal)
      .scrollBar(BarState.Off)
      .borderRadius(8)
      .border({ width: 1, color: Palette.raised })
    }
  }
}
