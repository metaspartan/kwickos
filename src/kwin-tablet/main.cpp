#include "tableteffect.h"

namespace KWin
{

KWIN_EFFECT_FACTORY_SUPPORTED(TabletEffect,
                              "metadata.json",
                              return TabletEffect::supported();)

}

#include "main.moc"
