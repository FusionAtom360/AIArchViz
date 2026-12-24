// SPDX-License-Identifier: MIT
// What is on the walking view: the reticle, the prompt under it and the line at
// the bottom center (T-600, mockups 20 to 22), and the Proposed items (spec
// 12.4) until the Esc menu has them.

#pragma once

#include "ArchVizOverlay.h"
#include "CoreMinimal.h"
#include "GameFramework/HUD.h"

#include "ArchVizHud.generated.h"

class UTexture2D;

/**
 * Draws what its pawn says, in pixels of the mockups at 720 lines and larger
 * with the window, and the Proposed lines of the pawn's package at the top
 * left.
 */
UCLASS()
class ARCHVIZBRIDGE_API AArchVizHud : public AHUD
{
	GENERATED_BODY()

public:
	virtual void DrawHUD() override;

private:
	/** Text lines on a dark box with its top left corner at (X, Y). */
	void DrawLines(const TArray<FString>& Lines, float X, float Y, float Scale);

	void DrawReticle(ArchViz::EReticle Reticle, float Scale);
	void DrawPrompt(const ArchViz::FPrompt& Prompt, float Scale);
	void DrawStatus(const ArchViz::FLine& Line, float Scale);

	/** The dark box with 2 px corners the prompt and the line lie on. */
	void DrawPill(float X, float Y, float Width, float Height, float Scale);

	/** A key's name in its outline, 20 by 18 at 720 lines. */
	void DrawKey(const TCHAR* Key, float X, float Y, float Scale);

	/** The open ring and the solid one, drawn smooth for the window's size. */
	UPROPERTY()
	TObjectPtr<UTexture2D> Ring;

	UPROPERTY()
	TObjectPtr<UTexture2D> Dot;

	float ReticleScale = 0;
};
