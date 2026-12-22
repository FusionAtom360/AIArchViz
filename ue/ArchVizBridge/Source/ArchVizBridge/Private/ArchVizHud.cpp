// SPDX-License-Identifier: MIT

#include "ArchVizHud.h"

#include "ArchVizPawn.h"
#include "ArchVizViewer.h"
#include "Engine/Canvas.h"
#include "Engine/Engine.h"
#include "Engine/Font.h"

void AArchVizHud::DrawLines(const TArray<FString>& Lines, float X, float Y, float Scale)
{
	UFont* Font = GEngine->GetSmallFont();
	const float Line = Font->GetMaxCharHeight() * Scale;
	const float Edge = 8 * Scale;
	float Width = 0;
	for (const FString& Text : Lines)
	{
		float W = 0, H = 0;
		GetTextSize(Text, W, H, Font, Scale);
		Width = FMath::Max(Width, W);
	}
	DrawRect(FLinearColor(0, 0, 0, 0.6f), X, Y, Width + 2 * Edge, Lines.Num() * Line + 2 * Edge);
	for (int32 I = 0; I < Lines.Num(); ++I)
	{
		DrawText(Lines[I], FLinearColor::White, X + Edge, Y + Edge + I * Line, Font, Scale);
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
	// Readable from a 720 line window up.
	const float Scale = FMath::Max(1.0f, Canvas->SizeY / 720.0f);
	const float Line = GEngine->GetSmallFont()->GetMaxCharHeight() * Scale;
	const float Edge = 8 * Scale;

	if (!Pawn->GetStatus().IsEmpty())
	{
		DrawLines({ Pawn->GetStatus() }, Edge, Canvas->SizeY - Line - 3 * Edge, Scale);
	}
	if (!Pawn->GetPrompt().IsEmpty())
	{
		// Above the status line.
		DrawLines({ Pawn->GetPrompt() }, Edge, Canvas->SizeY - 2 * Line - 6 * Edge, Scale);
	}
	if (!Pawn->GetSunLine().IsEmpty())
	{
		// Above both.
		DrawLines({ Pawn->GetSunLine() }, Edge, Canvas->SizeY - 3 * Line - 9 * Edge, Scale);
	}

	const TArray<FString>& Proposed = Pawn->GetViewer()->Loaded().Proposed;
	if (Proposed.IsEmpty())
	{
		return;
	}
	// A list too long for the screen ends with how many are left out; the
	// status, prompt and sun lines keep the bottom.
	const int32 Room = FMath::Max(1, FMath::FloorToInt32((Canvas->SizeY - 11 * Edge) / Line) - 4);
	const int32 Shown = Proposed.Num() <= Room ? Proposed.Num() : Room - 1;
	TArray<FString> Lines = { FString::Printf(TEXT("Proposed (%d)"), Proposed.Num()) };
	Lines.Append(Proposed.GetData(), Shown);
	if (Shown < Proposed.Num())
	{
		Lines.Add(FString::Printf(TEXT("and %d more"), Proposed.Num() - Shown));
	}
	DrawLines(Lines, Edge, Edge, Scale);
}
