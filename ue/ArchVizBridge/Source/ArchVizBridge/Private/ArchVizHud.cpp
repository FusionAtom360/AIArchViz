// SPDX-License-Identifier: MIT

#include "ArchVizHud.h"

#include "Engine/Canvas.h"
#include "Engine/Engine.h"
#include "Engine/Font.h"

void AArchVizHud::DrawHUD()
{
	Super::DrawHUD();
	if (Proposed.IsEmpty() || !Canvas)
	{
		return;
	}
	UFont* Font = GEngine->GetSmallFont();
	// Readable from a 720 line window up.
	const float Scale = FMath::Max(1.0f, Canvas->SizeY / 720.0f);
	const float Line = Font->GetMaxCharHeight() * Scale;
	const float Edge = 8 * Scale;

	// A list too long for the screen ends with how many are left out.
	const int32 Room = FMath::Max(1, FMath::FloorToInt32((Canvas->SizeY - 4 * Edge) / Line) - 2);
	const int32 Shown = Proposed.Num() <= Room ? Proposed.Num() : Room - 1;
	TArray<FString> Lines = { FString::Printf(TEXT("Proposed (%d)"), Proposed.Num()) };
	Lines.Append(Proposed.GetData(), Shown);
	if (Shown < Proposed.Num())
	{
		Lines.Add(FString::Printf(TEXT("and %d more"), Proposed.Num() - Shown));
	}

	float Width = 0;
	for (const FString& Text : Lines)
	{
		float W = 0, H = 0;
		GetTextSize(Text, W, H, Font, Scale);
		Width = FMath::Max(Width, W);
	}
	DrawRect(FLinearColor(0, 0, 0, 0.6f), Edge, Edge, Width + 2 * Edge, Lines.Num() * Line + 2 * Edge);
	for (int32 I = 0; I < Lines.Num(); ++I)
	{
		DrawText(Lines[I], FLinearColor::White, 2 * Edge, 2 * Edge + I * Line, Font, Scale);
	}
}
