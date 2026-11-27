import { describe, expect, test } from 'vitest'

import { linksIn } from './links'

describe('links in a description', () => {
  test('web and email addresses, in order, each once, without the sentence around them', () => {
    expect(
      linksIn(
        'Join https://meet.example.org/abc?x=1. Or mail Ann.Lee+cal@mail.example.co.uk, see (https://en.wikipedia.org/wiki/Foo_(bar)) and https://meet.example.org/abc?x=1!',
      ),
    ).toEqual([
      {
        text: 'https://meet.example.org/abc?x=1',
        url: 'https://meet.example.org/abc?x=1',
      },
      {
        text: 'Ann.Lee+cal@mail.example.co.uk',
        url: 'mailto:Ann.Lee+cal@mail.example.co.uk',
      },
      {
        text: 'https://en.wikipedia.org/wiki/Foo_(bar)',
        url: 'https://en.wikipedia.org/wiki/Foo_(bar)',
      },
    ])
  })

  test('an address inside a web address is part of it, and other schemes are not links', () => {
    expect(
      linksIn(
        'https://user@example.org/x mailto:desk@example.org javascript:alert(1) file:///etc ftp://example.org',
      ),
    ).toEqual([
      {
        text: 'https://user@example.org/x',
        url: 'https://user@example.org/x',
      },
      { text: 'mailto:desk@example.org', url: 'mailto:desk@example.org' },
    ])
  })

  test('text without addresses has none', () => {
    expect(linksIn('Bring the card. Room 4 @ second floor.')).toEqual([])
  })
})
