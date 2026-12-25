// SPDX-License-Identifier: MIT

#include "ArchVizHud.h"

#include "ArchVizLoading.h"
#include "ArchVizPawn.h"
#include "ArchVizReticle.h"
#include "ArchVizViewer.h"
#include "CanvasItem.h"
#include "Engine/Canvas.h"
#include "Engine/Engine.h"
#include "Engine/Font.h"
#include "Engine/Texture2D.h"
#include "Fonts/FontMeasure.h"
#include "Framework/Application/SlateApplication.h"
#include "Rendering/SlateRenderer.h"

namespace
{
	/** The mockups' colors, as the screen is to show them. */
	FLinearColor Screen(uint32 Rgb, float Alpha = 1)
	{
		FLinearColor Out = FLinearColor::FromPow22Color(FColor((Rgb >> 16) & 255, (Rgb >> 8) & 255, Rgb & 255));
		Out.A = Alpha;
		return Out;
	}

	constexpr uint32 Pill = 0x1b1b1b;
	constexpr float PillOpacity = 0.82f;
	constexpr uint32 KeyOutline = 0x909090;
	constexpr uint32 Bright = 0xffffff;
	constexpr uint32 Plain = 0xb4b4b4;
	constexpr uint32 ErrorText = 0xff6b6b;
	constexpr uint32 Track = 0x3a3a3a;

	/** The engine's Roboto, `Pixels` high in a window of 720 lines. */
	FSlateFontInfo Roboto(float Pixels, float Scale)
	{
		// Slate's sizes are points at 96 dots an inch.
		return FSlateFontInfo(GEngine->GetSmallFont(), Pixels * 0.75f * Scale, FName(TEXT("Regular")));
	}

	FVector2D Measure(const FString& Text, const FSlateFontInfo& Font)
	{
		return FSlateApplication::Get().GetRenderer()->GetFontMeasureService()->Measure(Text, Font);
	}

	/** `Text` from `X`, centered on the height `Middle`. */
	void Write(UCanvas& Canvas, const FString& Text, float X, float Middle, const FSlateFontInfo& Font, uint32 Color)
	{
		FCanvasTextItem Item(FVector2D(FMath::RoundToDouble(X), FMath::RoundToDouble(Middle - Measure(Text, Font).Y / 2)),
			FText::FromString(Text), Font, Screen(Color));
		Canvas.DrawItem(Item);
	}
}

void AArchVizHud::DrawHUD()
{
	Super::DrawHUD();
	const AArchVizPawn* Pawn = Cast<AArchVizPawn>(GetOwningPawn());
	if (!Pawn || !Pawn->GetViewer() || !Canvas)
	{
		return;
	}
	// The menu and the loading screen have the screen to themselves.
	if (Pawn->MenuOpen() || Pawn->Waiting())
	{
		return;
	}
	// Readable from a 720 line window up.
	const float Scale = FMath::Max(1.0f, Canvas->SizeY / 720.0f);

	DrawReticle(Pawn->Reticle(), Scale);
	if (Pawn->Reticle() == ArchViz::EReticle::Solid)
	{
		DrawPrompt(Pawn->GetPrompt(), Scale);
	}
	const ArchViz::FLine Said = Pawn->Line();
	if (!Said.Text.IsEmpty())
	{
		DrawStatus(Said, Scale);
	}
	else if (const ArchViz::FScreen* Reload = Pawn->GetReload())
	{
		// A key's line has the place while it stays (DEC-437).
		DrawReload(*Reload, Scale);
	}
}

void AArchVizHud::DrawReticle(ArchViz::EReticle Reticle, float Scale)
{
	if (Reticle == ArchViz::EReticle::Hidden)
	{
		return;
	}
	if (!Ring || !Dot || ReticleScale != Scale)
	{
		ReticleScale = Scale;
		Ring = ArchViz::MakeReticle(false, Scale);
		Dot = ArchViz::MakeReticle(true, Scale);
	}
	const UTexture2D* Picture = Reticle == ArchViz::EReticle::Solid ? Dot : Ring;
	if (!Picture || !Picture->GetResource())
	{
		return;
	}
	const FVector2D Size(Picture->GetSizeX(), Picture->GetSizeY());
	const FVector2D At(FMath::RoundToDouble((Canvas->SizeX - Size.X) / 2), FMath::RoundToDouble((Canvas->SizeY - Size.Y) / 2));
	FCanvasTileItem Item(At, Picture->GetResource(), Size, FLinearColor::White);
	Item.BlendMode = SE_BLEND_Translucent;
	Canvas->DrawItem(Item);
}

void AArchVizHud::DrawPill(float X, float Y, float Width, float Height, float Scale)
{
	const FLinearColor Color = Screen(Pill, PillOpacity);
	// The corners a row of pixels at a time, so nothing is drawn twice.
	const int32 Radius = FMath::RoundToInt32(2 * Scale);
	for (int32 Row = 0; Row < Radius; ++Row)
	{
		const float Below = Radius - Row - 0.5f;
		const float Inset = FMath::RoundToFloat(Radius - FMath::Sqrt(Radius * Radius - Below * Below));
		DrawRect(Color, X + Inset, Y + Row, Width - 2 * Inset, 1);
		DrawRect(Color, X + Inset, Y + Height - 1 - Row, Width - 2 * Inset, 1);
	}
	DrawRect(Color, X, Y + Radius, Width, Height - 2 * Radius);
}

void AArchVizHud::DrawKey(const TCHAR* Key, float X, float Y, float Scale)
{
	const FLinearColor Color = Screen(KeyOutline);
	const float Width = FMath::RoundToFloat(20 * Scale), Height = FMath::RoundToFloat(18 * Scale);
	const float Thick = FMath::Max(1.0f, FMath::RoundToFloat(Scale));
	// The corners' pixels are left out, which rounds them.
	DrawRect(Color, X + Thick, Y, Width - 2 * Thick, Thick);
	DrawRect(Color, X + Thick, Y + Height - Thick, Width - 2 * Thick, Thick);
	DrawRect(Color, X, Y + Thick, Thick, Height - 2 * Thick);
	DrawRect(Color, X + Width - Thick, Y + Thick, Thick, Height - 2 * Thick);
	const FSlateFontInfo Font = Roboto(11, Scale);
	Write(*Canvas, Key, X + (Width - Measure(Key, Font).X) / 2, Y + Height / 2, Font, Bright);
}

void AArchVizHud::DrawPrompt(const ArchViz::FPrompt& Prompt, float Scale)
{
	// 12 at each end, 10 after a key, 8 before the value, 12 before Q.
	const FSlateFontInfo Font = Roboto(13, Scale);
	const float Label = Measure(Prompt.Label, Font).X, Value = Measure(Prompt.Value, Font).X;
	const float Which = Prompt.Which.IsEmpty() ? 0 : (12 + 20 + 10) * Scale + Measure(Prompt.Which, Font).X;
	const float Width = FMath::RoundToFloat((12 + 20 + 10 + 8 + 12) * Scale + Label + Value + Which);
	const float Height = FMath::RoundToFloat(28 * Scale);
	float X = FMath::RoundToFloat((Canvas->SizeX - Width) / 2);
	const float Y = FMath::RoundToFloat(Canvas->SizeY / 2 + 26 * Scale);
	const float Middle = Y + Height / 2, KeyTop = FMath::RoundToFloat(Y + 5 * Scale);
	DrawPill(X, Y, Width, Height, Scale);
	X += FMath::RoundToFloat(12 * Scale);
	DrawKey(TEXT("E"), X, KeyTop, Scale);
	X += 30 * Scale;
	Write(*Canvas, Prompt.Label, X, Middle, Font, Bright);
	X += Label + 8 * Scale;
	Write(*Canvas, Prompt.Value, X, Middle, Font, Plain);
	if (!Prompt.Which.IsEmpty())
	{
		X += Value + 12 * Scale;
		DrawKey(TEXT("Q"), FMath::RoundToFloat(X), KeyTop, Scale);
		Write(*Canvas, Prompt.Which, X + 30 * Scale, Middle, Font, Plain);
	}
}

void AArchVizHud::DrawStatus(const ArchViz::FLine& Line, float Scale)
{
	const FSlateFontInfo Font = Roboto(13, Scale);
	const float Width = FMath::RoundToFloat(Measure(Line.Text, Font).X + 24 * Scale);
	const float Height = FMath::RoundToFloat(28 * Scale);
	const float X = FMath::Max(0.0f, FMath::RoundToFloat((Canvas->SizeX - Width) / 2));
	const float Y = FMath::RoundToFloat(Canvas->SizeY - 52 * Scale);
	DrawPill(X, Y, Width, Height, Scale);
	Write(*Canvas, Line.Text, X + 12 * Scale, Y + Height / 2, Font, Line.bError ? ErrorText : Bright);
}

void AArchVizHud::DrawReload(const ArchViz::FScreen& Reload, float Scale)
{
	const FSlateFontInfo Font = Roboto(13, Scale);
	const float Width = FMath::RoundToFloat(300 * Scale), Height = FMath::RoundToFloat(28 * Scale);
	const float X = FMath::RoundToFloat((Canvas->SizeX - Width) / 2);
	const float Y = FMath::RoundToFloat(Canvas->SizeY - 52 * Scale);
	const float Middle = Y + Height / 2;
	DrawPill(X, Y, Width, Height, Scale);
	Write(*Canvas, TEXT("Reloading"), X + 12 * Scale, Middle, Font, Bright);
	Write(*Canvas, ArchViz::StepText(Reload), X + 82 * Scale, Middle, Font, Plain);
	const FString Count = ArchViz::CountText(Reload);
	Write(*Canvas, Count, X + Width - 12 * Scale - Measure(Count, Font).X, Middle, Font, KeyOutline);
	const float LineX = FMath::RoundToFloat(X + 2 * Scale), LineY = FMath::RoundToFloat(Y + 26 * Scale);
	const float Long = FMath::RoundToFloat(296 * Scale);
	const float Thick = FMath::Max(1.0f, FMath::RoundToFloat(2 * Scale));
	DrawRect(Screen(Track), LineX, LineY, Long, Thick);
	DrawRect(Screen(Bright), LineX, LineY, FMath::RoundToFloat(Long * ArchViz::LineFraction(Reload)), Thick);
}
